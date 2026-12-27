use super::{pside_build, pside_profile, pside_verify};
use anyhow::{ensure, Context, Result};
use clap::Parser;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside locate",
    about = "Look up a source line from a Wasm trap in a local Debug build"
)]
struct Args {
    #[arg(help = "Local PsiDE build directory or ZIP")]
    output: PathBuf,
    #[arg(
        long,
        help = "Relative Wasm path within the output, e.g. site/tables.wasm"
    )]
    module: String,
    #[arg(long, value_parser = parse_offset, help = "Wasm byte offset in decimal or hexadecimal, e.g. 0x123")]
    offset: u32,
    #[arg(
        long,
        env = "CLPSI_PSIDE_SDK",
        help = "Absolute path to your trusted local PsiDE installation"
    )]
    sdk: PathBuf,
}

fn parse_offset(text: &str) -> Result<u32> {
    let (digits, radix) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => (hex, 16),
        None => (text, 10),
    };
    ensure!(
        digits.bytes().all(|c| c.is_ascii_hexdigit()),
        "expected a decimal or hexadecimal byte offset"
    );
    u32::from_str_radix(digits, radix).context("expected a 32-bit Wasm byte offset")
}

fn command(args: &Args, executable: &Path) -> Result<Command> {
    let (sdk, helper) = pside_build::trusted_sdk(&args.sdk)?;
    pside_profile::require_support(&sdk)?;
    let metadata = args.output.symlink_metadata()?;
    ensure!(
        metadata.is_dir() || metadata.is_file(),
        "choose a build directory or ZIP without links"
    );
    let output = args.output.canonicalize()?;
    ensure!(
        !sdk.starts_with(&output) && !executable.starts_with(&output),
        "select an SDK and Node runtime outside the build directory"
    );
    super::pside_debug::check_module(&args.module)?;
    if metadata.is_dir() {
        let mut path = output.clone();
        for part in args.module.split('/') {
            path.push(part);
            ensure!(
                !path.symlink_metadata()?.is_symlink(),
                "choose a module without links"
            );
        }
        ensure!(path.is_file(), "expected a regular .wasm file");
    }
    let mut child = Command::new(executable);
    child
        .env_clear()
        .current_dir(&sdk)
        .stdin(Stdio::null())
        .arg("--permission")
        .arg(format!("--allow-fs-read={}", pside_build::grant(&sdk)?))
        .arg(format!("--allow-fs-read={}", pside_build::grant(&output)?))
        .arg(helper)
        .arg("locate")
        .arg(&output)
        .arg("--module")
        .arg(&args.module)
        .arg("--offset")
        .arg(args.offset.to_string());
    Ok(child)
}

pub(super) fn run(words: &[String]) -> Result<()> {
    let args = Args::parse_from(
        std::iter::once("clpsi pside locate").chain(words.iter().map(String::as_str)),
    );
    let result = command(&args, &pside_verify::node()?.canonicalize()?)?
        .output()
        .context("starting the trusted PsiDE SDK")?;
    let clean = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect::<String>()
    };
    ensure!(
        result.status.success(),
        "source lookup failed. {}",
        clean(&result.stderr).trim()
    );
    print!("{}", clean(&result.stdout));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn offsets_accept_decimal_and_hexadecimal() {
        assert_eq!(parse_offset("0xABCD").unwrap(), 0xabcd);
        assert_eq!(parse_offset("0123").unwrap(), 123);
        for bad in ["", "-1", "+1", "0x", "0x100000000", "1.0", " x", "10a"] {
            assert!(parse_offset(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn locate_is_read_only_and_never_executes_in_the_output_tree() {
        let dir = pside_build::Scratch::new(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let sdk = dir.0.join("sdk");
        let output = dir.0.join("debug");
        fs::create_dir(&sdk).unwrap();
        fs::write(sdk.join("pside.mjs"), "").unwrap();
        fs::write(sdk.join("build-profiles.mjs"), "").unwrap();
        fs::create_dir_all(output.join("site")).unwrap();
        fs::write(output.join("site/sample.wasm"), []).unwrap();
        let mut args = Args {
            output: output.clone(),
            module: "site/sample.wasm".into(),
            offset: 255,
            sdk: sdk.clone(),
        };
        let node = dir.0.join("node");
        let cmd = command(&args, &node).unwrap();
        assert_eq!(cmd.get_current_dir(), Some(sdk.as_path()));
        assert_eq!(cmd.get_envs().count(), 0);
        let words = cmd
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(words[0], "--permission");
        assert_eq!(words[1], format!("--allow-fs-read={}", sdk.display()));
        assert_eq!(words[2], format!("--allow-fs-read={}", output.display()));
        assert_eq!(
            &words[4..],
            [
                "locate",
                output.to_str().unwrap(),
                "--module",
                "site/sample.wasm",
                "--offset",
                "255"
            ]
        );
        assert!(command(&args, &output.join("node")).is_err());
        args.output = dir.0.join("build.zip");
        fs::write(&args.output, []).unwrap();
        let archive = command(&args, &node).unwrap();
        assert_eq!(
            archive.get_args().nth(2).unwrap().to_str().unwrap(),
            format!("--allow-fs-read={}", args.output.display())
        );
        args.output = output.clone();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(output.join("site"), output.join("other")).unwrap();
            args.module = "other/sample.wasm".into();
            assert!(command(&args, &node).is_err());
        }
        for bad in [
            "../a.wasm",
            "..\\x.wasm",
            "site/../site/sample.wasm",
            "/x.wasm",
            "--sign",
            "x.js",
        ] {
            args.module = bad.into();
            assert!(command(&args, &node).is_err(), "{bad}");
        }
    }
}
