//! Host-only Git operations. No downloaded plugin chooses an executable,
//! reads a local repository or receives the account's private key.
use crate::{config::Home, gitsign};
use anyhow::{bail, Context, Result};
use std::process::Command;

pub(crate) fn local(verb: &str, args: &[String]) -> Result<bool> {
    match verb {
        "public-key" | "configure" | "sign-helper" | "verify-commit" => {}
        _ => return Ok(false), // the installed Git application's commands
    }
    let home = Home::locate()?;
    match (verb, args) {
        ("public-key", []) => gitsign::print_public_key(&home)?,
        ("sign-helper", _) => gitsign::helper(&home, args)?,
        ("configure", []) => configure(&home)?,
        ("verify-commit", [oid]) => {
            // Trust only this account's key. Do not consult a repository's
            // own allowed_signers or its override of the verification tool.
            if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|x| x.is_ascii_hexdigit()) {
                bail!("Pass a full commit ID.");
            }
            let key = gitsign::public_key(&home)?;
            let allowed = signers(&home, &key)?;
            let status = Command::new("git")
                .args([
                    "--no-replace-objects",
                    "-c",
                    "protocol.allow=never",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .env("GIT_NO_LAZY_FETCH", "1")
                .env("GIT_ALLOW_PROTOCOL", "")
                .env("GIT_TERMINAL_PROMPT", "0")
                .arg("-c")
                .arg(format!("gpg.ssh.allowedSignersFile={}", allowed.display()))
                .args([
                    "-c",
                    "gpg.ssh.program=/usr/bin/ssh-keygen",
                    "-c",
                    "gpg.openpgp.program=false",
                    "-c",
                    "gpg.x509.program=false",
                    "verify-commit",
                    oid,
                ])
                .status()?;
            if !status.success() {
                bail!("This commit did not verify with this account's Git key.");
            }
        }
        _ => bail!(
            "Usage: clpsi git {verb}{}",
            if verb == "verify-commit" {
                " COMMIT"
            } else {
                ""
            }
        ),
    }
    Ok(true)
}

fn signers(home: &Home, key: &str) -> Result<std::path::PathBuf> {
    use sha2::{Digest, Sha256};
    let path = home.path(format!(
        "git-{:x}.allowed",
        Sha256::digest(key.trim().as_bytes())
    ));
    crate::config::write_private(
        &path,
        format!("psibase namespaces=\"git\" {}\n", key.trim()).as_bytes(),
    )?;
    Ok(path.canonicalize()?)
}

#[cfg(unix)]
fn configure(home: &Home) -> Result<()> {
    let checked = Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .output()?;
    if !checked.status.success() {
        bail!("Run clpsi git configure inside a trusted local Git repository.");
    }
    let key = gitsign::public_key(home)?;
    let exe = std::env::current_exe()?.canonicalize()?;
    let dir = home.0.canonicalize()?;
    let helper = dir.join("clpsi-git-sign");
    if !helper.try_exists()? {
        std::os::unix::fs::symlink(&exe, &helper)?;
    }
    if helper.canonicalize()? != exe {
        bail!("The existing clpsi-git-sign does not point to this installation.");
    }
    let allowed = signers(home, &key)?;
    let value = |p: &std::path::Path| {
        p.to_str()
            .map(str::to_owned)
            .context("Git needs a UTF-8 path")
    };
    let settings = [
        ("gpg.ssh.program", value(&helper)?),
        ("gpg.ssh.allowedSignersFile", value(&allowed)?),
        ("user.signingkey", format!("key::{}", key.trim())),
        ("gpg.format", "ssh".into()),
        ("commit.gpgsign", "true".into()),
    ];
    for (name, v) in settings {
        if !Command::new("git")
            .args(["config", "--local", name, &v])
            .status()?
            .success()
        {
            bail!("Could not write {name} to the repository configuration.");
        }
    }
    println!("Enabled SSH commit signing for this repository. Confirm each signature in Vault.");
    Ok(())
}
#[cfg(not(unix))]
fn configure(_: &Home) -> Result<()> {
    bail!("Configure gpg.ssh.program to invoke clpsi git sign-helper on this platform.")
}
