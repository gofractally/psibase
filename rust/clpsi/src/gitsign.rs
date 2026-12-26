//! The terminal side of Vault Git signing. Git's SSH program receives the
//! exact unsigned bytes and a PUBLIC key. No private key or signing secret
//! passes through Git, an agent, command-line options or an environment variable.
use crate::config::{Home, Session};
use crate::vaultd::VaultClient;
use anyhow::{anyhow, bail, ensure, Context, Result};
use psibase_broker::broker::{Asker, HostCall, Kind};
use psibase_client_plugin::host::api::args;
use psibase_vault::{
    git::{self, Input},
    method,
};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

fn context(user: &str, chain: &str) -> Result<Input> {
    ensure!(
        psibase_vault::sealing::number_of(user) != 0
            && chain.len() == 64
            && chain.bytes().all(|b| b.is_ascii_hexdigit()),
        "Sign in through the browser first."
    );
    let mut id = [0; 32];
    for (i, byte) in id.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&chain[2 * i..2 * i + 2], 16)?
    }
    Ok(Input {
        chain: id,
        ..Input::default()
    })
}

fn current(home: &Home) -> Result<(VaultClient, String, Input)> {
    let session = Session::load(home);
    let user = session.user.context("Sign in through the browser first.")?;
    let asked = context(&user, session.chain.as_deref().unwrap_or_default())?;
    let vault = VaultClient::new(home);
    crate::unlock_vault_here(&vault)?;
    Ok((vault, user, asked))
}

pub fn public_key(home: &Home) -> Result<String> {
    let (vault, user, input) = current(home)?;
    read_key(&vault, &user, &input)
}
pub fn print_public_key(home: &Home) -> Result<()> {
    println!("{}", public_key(home)?);
    Ok(())
}
fn read_key(vault: &VaultClient, user: &str, input: &Input) -> Result<String> {
    let key = vault.git(
        user,
        method::GIT_PUBLIC_KEY,
        &Input {
            chain: input.chain,
            ..Input::default()
        },
        String::new(),
    )?;
    let data = key
        .strip_prefix("ecdsa-sha2-nistp256 ")
        .context("Invalid Git public key.")?;
    ensure!(
        data.len() == 140
            && data
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)),
        "Invalid Git key."
    );
    Ok(key)
}

fn sign(vault: &VaultClient, user: &str, method: &str, input: &Input, via: &str) -> Result<String> {
    let text = git::checked(method, input).map_err(|e| anyhow!("{e}"))?;
    let key = read_key(vault, user, input)?;
    ensure!(
        input.expected == key,
        "Git signing key mismatch. Review your configured public key."
    );
    let object = if method == method::GIT_SIGN_TAG {
        "tag"
    } else {
        "commit"
    };
    // Write directly to the controlling terminal, even when Git redirects
    // stderr. Neither standard input nor a generic --yes can approve a signature.
    let mut terminal = OpenOptions::new()
        .write(true)
        .open("/dev/tty")
        .context("Git signing requires a controlling terminal.")?;
    writeln!(
        terminal,
        "\n--- Git {object} requested by {via} ---\n{text}--- End of unsigned Git {object} ---"
    )?;
    let chain: String = input
        .chain
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    writeln!(terminal,"Sign as {user} on chain {chain}\nRepository label {} (outside the signed data)\nSigning key {key}\nSHA-256 {:x}",input.repository,Sha256::digest(&input.payload))?;
    terminal.flush()?;
    let password = rpassword::prompt_password(format!(
        "Enter the Vault password to sign this Git {object}, or press Enter to cancel: "
    ))?;
    ensure!(!password.is_empty(), "Git signing cancelled.");
    let armor = vault.git(user, method, input, password)?;
    ensure!(
        armor.starts_with("-----BEGIN SSH SIGNATURE-----\n")
            && armor.ends_with("-----END SSH SIGNATURE-----\n")
            && armor.len() < 1024,
        "Invalid signature from Vault."
    );
    Ok(armor)
}

/// Only the installed Git plugin on behalf of a live request. The broker
/// supplies its identity and root. The account must match this session.
pub fn plugin(vault: &VaultClient, chain: &str, user: &str, call: &HostCall) -> Result<String> {
    ensure!(
        call.kind == Kind::Plugin
            && call.app == "git"
            && call.from == "git"
            && !call.notification
            && call.root != 0
            && call.asker != Asker::Nobody,
        "Only an interactive Git plugin request can use a Git key."
    );
    let mut input = context(user, chain)?;
    let (method, account, repository, expected, payload) = match call.method.as_str() {
        "git_public_key" => {
            let a: args::git_public_key = psio::from_pssz(&call.body)?;
            ensure!(a.account == user, "Wrong Git account.");
            return read_key(vault, user, &input);
        }
        "git_sign_commit" => {
            let a: args::git_sign_commit = psio::from_pssz(&call.body)?;
            (
                method::GIT_SIGN_COMMIT,
                a.account,
                a.repository,
                a.expected,
                a.payload,
            )
        }
        "git_sign_tag" => {
            let a: args::git_sign_tag = psio::from_pssz(&call.body)?;
            (
                method::GIT_SIGN_TAG,
                a.account,
                a.repository,
                a.expected,
                a.payload,
            )
        }
        _ => bail!("Invalid Git operation."),
    };
    ensure!(account == user, "Wrong Git account.");
    input.repository = repository;
    input.expected = expected;
    input.payload = payload;
    sign(vault, user, method, &input, &call.origin)
}

fn file(path: &str, max: usize) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    ensure!(file.metadata()?.is_file(), "Expected a regular file.");
    let mut bytes = Vec::new();
    file.take(max as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= max, "Git input is too large.");
    Ok(bytes)
}

/// OpenSSH's -Y protocol as invoked by Git. Verification stays with the
/// system tool. No other operation or signing namespace is forwarded.
pub fn helper(home: &Home, args: &[String]) -> Result<()> {
    ensure!(
        args.first().map(String::as_str) == Some("-Y"),
        "Expected a Git SSH signing request."
    );
    match args.get(1).map(String::as_str) {
        Some("find-principals" | "verify" | "check-novalidate") => {
            // Reject secondary -Y directives and unrelated ssh-keygen modes.
            let mut options = args[2..].iter();
            while let Some(option) = options.next() {
                match option.as_str() {
                    "-f" | "-s" | "-I" | "-r" => {
                        options
                            .next()
                            .context("Missing Git verification argument.")?;
                    }
                    "-n" => ensure!(
                        options.next().map(String::as_str) == Some("git"),
                        "Only the Git namespace is allowed."
                    ),
                    flag if flag.strip_prefix("-Overify-time=").is_some_and(|t| {
                        !t.is_empty() && t.bytes().all(|n| n.is_ascii_digit() || n == b'Z')
                    }) => {}
                    _ => bail!("Unsupported SSH verification option."),
                }
            }
            use std::os::unix::process::CommandExt;
            let failed = std::process::Command::new("/usr/bin/ssh-keygen")
                .args(args)
                .exec();
            return Err(failed.into());
        }
        Some("sign") => {}
        _ => bail!("Unsupported SSH operation."),
    }
    let mut key = None;
    let mut namespace = None;
    let mut args = args[2..].iter().peekable();
    let path = loop {
        let arg = args
            .next()
            .context("Git needs a temporary unsigned object file.")?;
        match arg.as_str() {
            "-U" => {}
            "-n" if namespace.is_none() => namespace = args.next(),
            "-f" if key.is_none() => key = args.next(),
            _ if !arg.starts_with('-') && args.peek().is_none() => break arg,
            _ => bail!("Unsupported Git signing option."),
        }
    };
    ensure!(
        namespace.map(String::as_str) == Some("git"),
        "Only the Git namespace is allowed."
    );
    let public = String::from_utf8(file(
        key.context("Provide your Vault public key file.")?,
        4096,
    )?)?;
    ensure!(
        public.lines().count() == 1,
        "Expected exactly one public key."
    );
    let payload = file(path, git::MAX_PAYLOAD)?;
    let method = if payload.starts_with(b"object ") {
        method::GIT_SIGN_TAG
    } else {
        method::GIT_SIGN_COMMIT
    };
    let (vault, user, mut input) = current(home)?;
    input.payload = payload;
    input.expected = public
        .split_ascii_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let cwd = std::env::current_dir()?;
    input.repository = Path::new(&cwd)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| {
            n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .unwrap_or("local")
        .to_string();
    let armor = sign(&vault, &user, method, &input, "local Git")?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(format!("{path}.sig"))?;
    out.write_all(armor.as_bytes())?;
    Ok(())
}
