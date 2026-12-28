//! CLI policy for a PsiBrowser enrollment. Installation is explicit and
//! independent of the node serving the chain. A retained profile never falls
//! back to a network-provided module when the operator file is unreadable.
use super::{
    apps,
    config::{Home, Session},
    light,
    node::Node,
    Cli, Command,
};
use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

fn profile(home: &Home, node: &Node) -> PathBuf {
    let authority = node.root_authority();
    home.path("networks").join(format!("{}.light", authority))
}
fn application(cli: &Cli) -> bool {
    matches!(
        cli.command,
        None | Some(
            Command::App(_)
                | Command::Open(_)
                | Command::Login { .. }
                | Command::Apps
                | Command::Call { .. }
                | Command::Describe { .. }
                | Command::Session { .. }
                | Command::Light { .. }
                | Command::Broker { .. }
                | Command::Send { .. }
        )
    )
}
fn origin(cli: &Cli, session: &Session) -> Result<Node> {
    let options = &cli.node;
    let api = options
        .api
        .as_ref()
        .or(session.api.as_ref())
        .context("Specify the enrolled network with -a https://<network>")?;
    let same = Some(api) == session.api.as_ref();
    Node::new(
        api,
        None,
        options
            .ca
            .as_deref()
            .or_else(|| same.then_some(session.ca.as_deref()).flatten()),
        false,
    )
}
pub(super) async fn start(cli: &Cli) -> Result<()> {
    if !application(cli) {
        return Ok(());
    }
    let options = &cli.node;
    if let Some(Command::App(words)) = &cli.command {
        if words
            .iter()
            .any(|v| v == "--light" || v.starts_with("--light="))
        {
            bail!("Place --light FILE before the app name");
        }
    }
    let home = Home::locate()?;
    let session = Session::load(&home);
    if options.api.is_none()
        && session.api.is_none()
        && options.light.is_none()
        && !matches!(cli.command, Some(Command::Light { .. }))
    {
        return Ok(());
    }
    let node = origin(cli, &session)?;
    let file = profile(&home, &node);
    let stored = match file.symlink_metadata() {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    let enrollment = if stored {
        ensure!(
            options.light.is_none() || options.light.as_ref() == Some(&file),
            "This network already has an enrollment at {}. Omit --light to use it.",
            file.display()
        );
        &file
    } else if let Some(path) = options.light.as_ref() {
        path
    } else if matches!(cli.command, Some(Command::Light { .. })) {
        bail!("Select a trusted PsiBrowser enrollment with --light FILE before light")
    } else {
        return Ok(());
    };
    ensure!(
        options.dev.is_empty() && !options.local && options.proxy.is_none(),
        "Light mode requires a direct connection without --dev, --local or --proxy"
    );
    if session.api.as_deref() == Some(node.api.as_str())
        || options.api.is_none()
        || options.api == session.api
    {
        ensure!(
            session.proxy.is_none(),
            "This session uses a proxy. Use a separate home with a direct enrolled network."
        );
    }
    ensure!(
        !matches!(
            &cli.command,
            Some(
                Command::Broker { .. }
                    | Command::Send { .. }
                    | Command::Login {
                        network: Some(_),
                        ..
                    }
            )
        ),
        "Light mode requires a private terminal on a single network"
    );
    let remember = matches!(cli.command, Some(Command::Light { remember: true, .. })) && !stored;
    let bytes = light::install(enrollment, &node, &home.path("light-state"))?;
    let wanted = light::chain_id().context("Missing verified chain")?;
    ensure!(
        node.chain_id().await? == wanted,
        "Node and verified chain disagree"
    );
    if options.api.is_none() || options.api == session.api {
        ensure!(
            session.chain.as_deref().is_none_or(|value| value == wanted),
            "Signed-in account belongs to a different chain"
        );
    }
    if remember {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        fs::create_dir_all(file.parent().unwrap())?;
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file)?;
        out.write_all(&bytes)?;
        out.sync_all()?;
        eprintln!("Saved trusted network profile at {}", file.display());
    }
    Ok(())
}

pub(super) fn status(cli: &Cli, service: Option<&str>, view: bool) -> Result<()> {
    let context = super::context(&cli.node)?;
    let node = context.args.node()?;
    if let Some(service) = service {
        ensure!(
            psibase_broker::valid_app(service),
            "Expected an app account name"
        );
        let path = if view {
            apps::VIEW_FILE
        } else {
            apps::PLUGIN_FILE
        };
        let bytes = light::fetch(&node, service, path)?;
        let pin = crate::wasm_pins::expected(service, path)?;
        crate::wasm_pins::checked_hash(service, path, &bytes, pin)?;
        println!(
            "Verified {service}/{path}  {:x}  {} bytes",
            Sha256::digest(&bytes),
            bytes.len()
        );
    }
    let (number, id) = light::head().context("No signed head")?;
    println!(
        "{}  chain {}\nSigned deployment checkpoint {number}  {id}",
        node.root_authority(),
        light::chain_id().context("Missing verified chain")?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn app_commands_and_views_follow_the_same_enrollment_policy() {
        for name in ["example", "another"] {
            for suffix in [
                "",
                "help",
                "build folder",
                "test file script",
                "ask model prompt",
            ] {
                let cli = Cli::try_parse_from(
                    ["clpsi", name].into_iter().chain(suffix.split_whitespace()),
                )
                .unwrap();
                assert!(matches!(cli.command, Some(Command::App(_))));
                assert!(application(&cli));
            }
        }
    }
}
