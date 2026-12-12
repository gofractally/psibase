//! `psibrowser`: a psibase network in a window of its own, in one of two
//! modes.
//!
//! `--mode full` (the default), a full node with a window. One process: the node (`psinode`, on a thread of its own) syncs the
//! network into a database of its own and serves it on a loopback port;
//! the window (the operating system's web view, on the main thread) shows
//! the network's apps from there. Nothing a page loads comes from another
//! machine: what leaves this one is the peer link.
//!
//! `--mode light`: no node. The network is followed by its producers'
//! signatures, every file of an app is checked against what the chain
//! published before the window is given it, and what an app asks of the
//! network is answered by a provider (light.rs, `LIGHT.md`).
//!
//! `README.md` has what this is a first step of.

mod forward;
mod light;
mod monitor;
mod node;
mod proxy;
mod session;
mod passkeys;
mod shell;
mod tls;
mod webcrypto;

use node::NodeConfig;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
Usage: psibrowser [options] [-- <psinode options>]

  --mode <full|light>
                     full (the default): a node of this program's own
                     syncs the network and the window shows it from there.
                     Private (no one is asked anything) and fast; needs
                     the bandwidth and disk to keep up with the network.
                     light: no node. The network is followed by its
                     producers' signatures; every file of an app is
                     checked against what the chain published before it is
                     shown; what an app asks is answered by a provider
                     (--peer), on its word. See LIGHT.md.
  --peer <url>       A node to sync from (may be given more than once).
                     In light mode: the provider(s), over plain HTTP
  --data <dir>       Where this browser keeps its state
                     (default: the user's application data directory)
  --prefix <dir>     An installation whose share/psibase/packages has the
                     node-local services (default: the embedded ones, or
                     the installation the executable is in)
  --name <domain>    The network's own domain. The window shows the
                     network under it (https://<app>.<domain>/), through a
                     proxy inside this program: the name is never looked
                     up and always means this node. Other sites an app
                     calls are reached as from any browser.
                     Without it the window uses the local name below, under
                     which WebKit keeps each app apart from the supervisor.
  --host <name>      The local name the node also answers to, for tools
                     (default: psibase.localhost)
  --port <n>         The loopback port for plain HTTP (default: a free one)
  --tls-port <n>     The loopback port the window is served on, over HTTPS
                     (default: a free one)
  --skip-transaction-proofs
                     Full mode only. Trust the producers: blocks need
                     their signatures and are executed here, but the
                     proofs of the transactions in them are not verified
                     (default: verify everything)
  --chain <id>       Light mode: the network's chain id (64 hex digits),
                     from a source you trust. Needed the first time; kept
                     in the data directory after. It is the one thing
                     light mode takes on your word
  --show-unverified  Light mode: also show pages and code the chain gives
                     nothing to check against (apps not yet published in
                     the network's file store), on the provider's word.
                     The window's title says UNVERIFIED on such a page
  --headless         No window: the node (or light mode's listener) only;
                     prints where it serves
  --no-wait          Show the network's pages at once, not when the head
                     block is recent
  --help
";

struct Args {
    config: NodeConfig,
    /// `Some`: light mode.
    light: Option<light::LightOptions>,
    headless: bool,
    no_wait: bool,
}

fn default_data_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or("HOME is not set; give --data")?;
    if cfg!(target_os = "macos") {
        return Ok(home.join("Library").join("Application Support").join("psibrowser"));
    }
    Ok(std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share"))
        .join("psibrowser"))
}

fn parse(mut argv: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let (mut peers, mut extra) = (Vec::new(), Vec::new());
    let (mut data, mut prefix, mut port, mut tls_port) = (None, None, None, None);
    let mut host = "psibase.localhost".to_string();
    let mut name = None;
    let (mut headless, mut no_wait, mut skip_transaction_proofs) = (false, false, false);
    let (mut mode, mut chain, mut show_unverified) = ("full".to_string(), None, false);
    while let Some(arg) = argv.next() {
        let mut value = |name: &str| argv.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--peer" => peers.push(value("--peer")?),
            "--data" => data = Some(PathBuf::from(value("--data")?)),
            "--prefix" => prefix = Some(PathBuf::from(value("--prefix")?)),
            "--host" => host = value("--host")?,
            "--name" => name = Some(value("--name")?.to_ascii_lowercase()),
            "--port" => port = Some(value("--port")?.parse::<u16>().map_err(|e| format!("--port: {e}"))?),
            "--mode" => mode = value("--mode")?,
            "--skip-transaction-proofs" => skip_transaction_proofs = true,
            "--chain" => {
                let text = value("--chain")?;
                chain = Some(psibrowser_light::unhex32(&text.to_ascii_lowercase()).ok_or("--chain: a chain id is 64 hex digits")?);
            }
            "--show-unverified" => show_unverified = true,
            "--tls-port" => tls_port = Some(value("--tls-port")?.parse::<u16>().map_err(|e| format!("--tls-port: {e}"))?),
            "--headless" => headless = true,
            "--no-wait" => no_wait = true,
            "--" => {
                extra.extend(argv);
                break;
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    let light = match mode.as_str() {
        "full" if chain.is_some() || show_unverified => return Err("--chain and --show-unverified are options of --mode light".to_string()),
        "full" => None,
        "light" if skip_transaction_proofs => return Err("--skip-transaction-proofs is an option of --mode full: light mode executes no transactions".to_string()),
        "light" if !extra.is_empty() => return Err("light mode has no node to give options to".to_string()),
        "light" => Some(light::LightOptions { chain, show_unverified }),
        other => return Err(format!("--mode {other}: full or light")),
    };
    let data = match data {
        Some(data) => data,
        None => default_data_dir()?,
    };
    let data = if data.is_absolute() {
        data
    } else {
        std::env::current_dir().map_err(|e| e.to_string())?.join(data)
    };
    std::fs::create_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;
    let port = match port {
        Some(port) => port,
        None => node::free_port().map_err(|e| format!("no free loopback port: {e}"))?,
    };
    // The window is served over HTTPS (tls.rs); headless, there is none.
    let tls_port = match (headless, tls_port) {
        (true, None) => None,
        (_, Some(port)) => Some(port),
        (false, None) => Some(node::free_port().map_err(|e| format!("no free loopback port: {e}"))?),
    };
    Ok(Some(Args {
        config: NodeConfig { database: data.join("db"), prefix, host, name, port, tls_port, peers, skip_transaction_proofs, extra },
        light,
        headless,
        no_wait,
    }))
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            eprint!("{USAGE}");
            return ExitCode::FAILURE;
        }
        Err(message) => {
            eprintln!("psibrowser: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    if !args.headless && args.config.name.is_none() {
        eprintln!("psibrowser: no --name: under a local name the web view keeps each app apart from the supervisor, and signed-in apps do not work");
    }
    let code = match (args.headless, args.light) {
        (true, None) => shell::headless(args.config),
        (true, Some(light)) => shell::headless_light(args.config, light),
        (false, light) => shell::window(args.config, args.no_wait, light),
    };
    ExitCode::from(code)
}
