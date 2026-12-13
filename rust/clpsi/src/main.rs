//! clpsi: the interactive terminal client for psibase.
//!
//! It is the second host of an app's client side (the first is a browser):
//! it loads the app's client plugin and its terminal view, both plain wasm
//! modules, carries every message between them as a broker, and gives them
//! the network, the user's keys and the terminal.
//!
//! ```text
//! clpsi -a https://psibase.example key import alice.pem --name alice
//! clpsi -a https://psibase.example login alice
//! clpsi tokens                                   the wallet, full screen
//! clpsi describe tokens                          its client plugin's methods, events, tables
//! clpsi call tokens balances '{"page":{"first":10}}'
//! clpsi call tokens send '{"token":1,"to":"bob","amount":"5","memo":"","require_ack":false}' --yes
//! ```

mod across;
mod appkeys;
mod apps;
mod brokerd;

mod config;
mod driver;
mod events;
mod files;
mod floor_record;
mod handoff;
mod keep;
mod networks;
mod node;
mod outside;
mod pql;
mod reflect;
mod refusal;
mod screen;
mod settings;
mod signin;
mod tui;
mod vaultd;
mod views;
mod wasm;

use anyhow::{anyhow, bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use config::{Home, Session};
use driver::{Driver, Unattended};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use vaultd::VaultClient;

/// A line for the developer: what modules log, what the broker refused.
/// To the file `$CLPSI_LOG`, if it is set (the terminal is the app's).
pub fn dev_log(line: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("CLPSI_LOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

#[derive(Parser)]
#[command(
    name = "clpsi",
    version,
    about = "The interactive terminal client for psibase"
)]
struct Cli {
    #[command(flatten)]
    node: NodeOptions,
    /// None: clpsi's home screen, the apps there are.
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Args, Clone)]
struct NodeOptions {
    /// The node: https://psibase.example. Remembered by `login`.
    #[arg(short = 'a', long, global = true)]
    api: Option<String>,
    /// Reach the node through a local socket: unix:/path/to/socket
    #[arg(long, global = true)]
    proxy: Option<String>,
    /// A certificate authority to trust besides the system's (a PEM file)
    #[arg(long, global = true)]
    cacert: Option<String>,
    /// Read no earlier than this block: an answer the node gives as of an
    /// earlier one is asked for again (for a moment) until it is of this
    /// block or later. What `clpsi call` prints as "applied in block N"
    /// for a transaction (where the node named no block: "as of block N")
    /// is what the next call passes here to read its own write: the
    /// client asks again; the node holds nothing.
    #[arg(long, global = true)]
    at_least_block: Option<u32>,
    /// An operator's allowance: say `x-psibase-local` to a node on this machine
    #[arg(long, global = true)]
    local: bool,
    /// Load an app's modules (client/client-plugin.wasm, cli/cli.wasm) from a directory: tokens=./dir
    #[arg(long, global = true, value_name = "SERVICE=DIR")]
    dev: Vec<String>,
    /// Signing in through the browser: show the link, do not open a browser
    #[arg(long, global = true)]
    no_browser: bool,
}

// AN OPTION WHOSE VALUE IS TEXT A PROGRAM MADE (a nonce and whatever else
// is base64url, an id, a key's name, which may hold `-` anywhere) takes
// `allow_hyphen_values`: one value in 64 of base64url begins with "-", and
// without it `--nonce -Nc…` is refused as "unexpected argument '-N'". And
// where clpsi itself writes such a command for a person to run, it writes
// `--option=value` ([`option`]), which any parser takes. The unit test
// `a_value_that_begins_with_a_dash_is_a_value` lists them all: add a new
// one there.
#[derive(Subcommand)]
enum Command {
    /// Sign in as an account whose key is in the vault
    Login {
        account: String,
        /// The key's name in the vault (default: the account's name)
        #[arg(long, allow_hyphen_values = true)]
        key: Option<String>,
        /// Sign in on ANOTHER network, beside the one this terminal is
        /// signed in on: its address (closed.localhost:8843). What you
        /// send to somebody there then arrives by itself.
        #[arg(long, value_name = "ADDRESS")]
        network: Option<String>,
    },
    /// Send tokens to somebody on another network: clpsi send 10 PSI to bob@closed.localhost
    Send {
        amount: String,
        /// The token: its symbol
        token: String,
        /// Who receives it: `to name@network`
        #[arg(num_args = 1..=2, value_name = "to NAME@NETWORK")]
        to: Vec<String>,
        /// How many days it can be received there (1 to 22; 7 where nothing is said)
        #[arg(long)]
        days: Option<u16>,
        /// The account it leaves from, where it is not this terminal's own: account@network
        #[arg(long, value_name = "ACCOUNT@NETWORK")]
        from: Option<String>,
        /// Send without the question
        #[arg(long)]
        yes: bool,
        /// Say more: the transaction, the transfer's number, a refusal as it was given
        #[arg(long)]
        details: bool,
    },
    /// FOR TESTS of the sign-in page (refused unless CLPSI_TEST_SIGN_IN=1):
    /// the real listener and unsealing of the browser sign-in, with a
    /// GIVEN one-time key and port; what arrives is written as JSON, and
    /// nothing touches the vault or a node
    SignIn {
        /// The one-time private key (P-256): a PKCS #8 PEM file, or a file of 64 hex digits
        #[arg(long)]
        test_key: PathBuf,
        /// The port on 127.0.0.1 to listen on (1024 to 65535)
        #[arg(long)]
        port: u16,
        /// The nonce, base64url of 16 bytes (default: a random one)
        #[arg(long, allow_hyphen_values = true)]
        nonce: Option<String>,
        /// The chain id a record must name (default: any)
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        chain: String,
        /// The network's root host, for the link
        #[arg(long, default_value = "psibase.localhost")]
        root: String,
        /// (The output is JSON lines either way.)
        #[arg(long)]
        json: bool,
    },
    /// The outside hosts each app may contact: your list on this network
    Outside {
        #[command(subcommand)]
        command: Option<OutsideCommand>,
    },
    /// Forget who is signed in
    Logout {
        /// On another network this terminal is signed in on: its address
        #[arg(long, value_name = "ADDRESS")]
        network: Option<String>,
    },
    /// Who is signed in, and where
    Whoami,
    /// The vault's keys
    Key {
        #[command(subcommand)]
        command: KeyCommand,
    },
    /// Call a method of an app's client plugin; arguments and result are JSON
    Call {
        service: String,
        method: String,
        /// The arguments: {"name": value, ...} or [value, ...]
        json: Option<String>,
        /// Approve the transactions the call makes
        #[arg(long)]
        yes: bool,
    },
    /// An app's client plugin, driven by lines on standard input (for scripts)
    Session {
        service: String,
        #[arg(long)]
        yes: bool,
    },
    /// The methods, events and tables of an app's client plugin
    Describe {
        service: String,
        /// The schema itself, as JSON
        #[arg(long)]
        json: bool,
        /// Its interface as TypeScript: the types a web view is checked with
        #[arg(long)]
        typescript: bool,
    },
    /// The apps that have a client plugin or a terminal view
    Apps,
    /// The vault process: the user's keys, in a process of their own
    Vault {
        #[command(subcommand)]
        command: VaultCommand,
    },
    /// The broker process: the signed-in user's plugins and views, in a
    /// process of their own that terminals attach to
    Broker {
        #[command(subcommand)]
        command: BrokerCommand,
    },
    /// Your settings on this network, as Home's Settings has them, and
    /// this terminal's vault: `clpsi settings`, `clpsi settings <section>`
    Settings(SettingsArgs),
    /// What this terminal signed for you: `clpsi activity`, `clpsi activity <id>`
    Activity(ActivityArgs),
    /// Open an app, full screen (no app: the home screen)
    Open(OpenArgs),
    /// `clpsi <app>` opens the app
    #[command(external_subcommand)]
    App(Vec<String>),
}

/// How a settings screen is drawn, where that is not this terminal's own way.
#[derive(Args)]
struct LookArgs {
    /// Draw from made-up data instead of this terminal's: empty, typical, heavy or as-web
    #[arg(long, value_name = "SCENARIO")]
    mock: Option<String>,
    /// Draw for this many columns (default: the terminal's; 80 where there is none)
    #[arg(long)]
    width: Option<usize>,
}

#[derive(Args)]
struct SettingsArgs {
    /// A section (general, apps, limits, activity, keys, connections,
    /// vault), then a press as the section shows it; or `screens`: every
    /// screen from made-up data, at 80 and 120 columns
    words: Vec<String>,
    /// Yes to the question a press asks first
    #[arg(long)]
    yes: bool,
    /// With `connections remove-host`: the app whose plugin contacts the host, where it is another
    #[arg(long)]
    via: Option<String>,
    #[command(flatten)]
    look: LookArgs,
}

#[derive(Args)]
struct ActivityArgs {
    /// An entry's id; or `staged <number> [accept|reject]`
    words: Vec<String>,
    /// Only this app's
    #[arg(long)]
    app: Option<String>,
    /// Only these: failed, refused, or open (not settled)
    #[arg(long)]
    state: Option<String>,
    /// Only what names this: an app, a service or an action
    #[arg(long)]
    search: Option<String>,
    #[command(flatten)]
    look: LookArgs,
}

#[derive(Args)]
struct OpenArgs {
    app: Option<String>,
    /// No terminal: play `--keys` and write the screen as text
    #[arg(long)]
    headless: bool,
    /// Keys and waits for --headless, separated by spaces (see the README)
    #[arg(long, default_value = "", allow_hyphen_values = true)]
    keys: String,
    /// The screen's size for --headless
    #[arg(long, default_value = "100x30")]
    size: String,
    /// Approve transactions without the question (for --headless tests of other things)
    #[arg(long)]
    yes: bool,
    /// A broker of this process's own (its own plugin instances and
    /// views), not the user's broker process: for what needs to be alone
    #[arg(long)]
    private: bool,
}

#[derive(Subcommand)]
enum BrokerCommand {
    /// Run the signed-in user's broker process (clpsi starts it itself
    /// when a terminal is opened and none runs)
    Serve,
    /// End it: a terminal attached to it says so
    Stop,
    /// Whether it runs
    Status,
}

#[derive(Subcommand)]
enum VaultCommand {
    /// Run the vault (clpsi starts it itself when a key is first needed)
    Serve,
    /// End it: every key is locked until its passphrase is given again
    Stop,
    /// Whether it runs
    Status,
}

#[derive(Subcommand)]
enum OutsideCommand {
    /// Show the list (the default)
    List,
    /// Let an app contact a host outside the network: https://<host>, exactly that host
    Allow {
        /// The app whose view you are in when it asks
        app: String,
        /// The host: a domain name, with a port if it is not 443
        host: String,
        /// The app whose plugin makes the request, where it is another app's (called by the first)
        #[arg(long)]
        via: Option<String>,
    },
    /// Take an allowance back
    Remove {
        app: String,
        host: String,
        #[arg(long)]
        via: Option<String>,
    },
}

#[derive(Subcommand)]
enum KeyCommand {
    /// Make a key
    Generate { name: String },
    /// Take in a key: a PEM file (P-256 or secp256k1), or a file holding
    /// a secp256k1 key in WIF
    Import {
        file: PathBuf,
        /// The key's name in the vault (default: the file's name)
        #[arg(long, allow_hyphen_values = true)]
        name: Option<String>,
    },
    /// Write a key out: as it was taken in, or in the form asked for
    Export {
        name: String,
        /// As a PKCS #8 PEM document
        #[arg(long, conflicts_with = "wif")]
        pem: bool,
        /// As WIF (a secp256k1 key only)
        #[arg(long)]
        wif: bool,
    },
    /// Put a key under a passphrase of your own. A key that came from the
    /// browser is kept under one clpsi made and keeps for you; after
    /// this, clpsi keeps none for the key and asks for yours. The new
    /// passphrase is asked for on the terminal (or, where the input is
    /// not a terminal, read as one line of it); never an argument.
    Passphrase { name: String },
    /// A key's public key
    Public { name: String },
    /// The keys in the vault
    List,
}

/// An option and its value as clpsi writes them in a command it shows a
/// person: one word, `--name=value`, which is read as that option's value
/// whatever the value begins with (a value that begins with "-", written
/// as a second word, is an option to most parsers).
fn option(name: &str, value: &str) -> String {
    format!("--{name}={value}")
}

/// The vault's passphrase: `$CLPSI_PASSPHRASE`, or asked for on the terminal.
fn passphrase(prompt: &str) -> Result<String> {
    if let Ok(passphrase) = std::env::var("CLPSI_PASSPHRASE") {
        return Ok(passphrase);
    }
    Ok(rpassword::prompt_password(prompt)?)
}

/// Unlocks the key `key` of the vault: with the passphrase given
/// beforehand; else with the one clpsi keeps for it, silently; and only
/// where there is none, or it does not open the key, with one asked for.
fn unlock(vault: &VaultClient, home: &Home, key: &str, prompt: &str) -> Result<()> {
    if let Ok(passphrase) = std::env::var("CLPSI_PASSPHRASE") {
        return vault.unlock(key, &passphrase);
    }
    if keep::unlock_with(vault, key, &keep::Keep::locate(home).kept(key)) {
        return Ok(());
    }
    vault.unlock(key, &rpassword::prompt_password(prompt)?)
}

/// A new passphrase of the user's own: asked for twice on the terminal;
/// where the input is no terminal, one line of it.
fn new_passphrase() -> Result<String> {
    use std::io::IsTerminal;
    let passphrase = if std::io::stdin().is_terminal() {
        let first = rpassword::prompt_password("A passphrase of your own to keep the key under: ")?;
        if rpassword::prompt_password("Once more: ")? != first {
            bail!("the two were not the same: nothing was changed");
        }
        first
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line.trim_end_matches(['\n', '\r']).to_string()
    };
    if passphrase.is_empty() {
        bail!("a passphrase to keep the key under is needed: nothing was changed");
    }
    Ok(passphrase)
}

/// The signed-in account is signed out of this home ([`keep::sign_out`]):
/// the passphrase clpsi kept for its key is removed, and the key it
/// opened, which nobody can open any more, is deleted from the vault. A
/// key under a passphrase the user typed stays, as before. What REMAINS
/// on this machine (a store that did not let go of the passphrase; the
/// key's file, then kept and put aside) is said to the user, on the
/// terminal: not only in the developer's log.
fn forget_key_of(home: &Home, key: Option<&str>) {
    let Some(key) = key else { return };
    for line in keep::sign_out(&keep::Keep::locate(home), &VaultClient::new(home), key) {
        eprintln!("clpsi: {line}");
    }
}

/// `clpsi logout`, and "Sign out of this terminal" in Settings: nobody
/// is signed in on this home's own network after it.
fn sign_out_here(home: &Home) -> Result<()> {
    let mut session = Session::load(home);
    forget_key_of(home, session.key.as_deref());
    session.user = None;
    session.token = None;
    session.key = None;
    session.save(home)
}

fn mock_scenario(name: &str) -> Result<settings::dummy::Scenario> {
    settings::dummy::Scenario::of(name)
        .ok_or_else(|| anyhow!("--mock takes empty, typical, heavy or as-web, not {name}"))
}

/// Colour on a settings screen: the terminal's word (`settings::text::paint_for`).
fn settings_paint() -> settings::text::Paint {
    use std::io::IsTerminal;
    settings::text::paint_for(
        std::io::stdout().is_terminal(),
        std::env::var("NO_COLOR").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
    )
}

/// Runs a press against the hooks (this terminal's, or `--mock`'s) and
/// shows the place it leaves: the screen, then what the press said.
fn show_settings(
    look: &LookArgs,
    press: impl FnOnce(&mut dyn settings::hooks::Hooks) -> settings::hooks::Answer<settings::Shown>,
) -> Result<()> {
    use std::io::IsTerminal;
    let width = look
        .width
        .or_else(|| {
            std::io::stdout()
                .is_terminal()
                .then(|| {
                    crossterm::terminal::size()
                        .ok()
                        .map(|(columns, _)| columns as usize)
                })
                .flatten()
        })
        .unwrap_or(80);
    let mut hooks: Box<dyn settings::hooks::Hooks> = match &look.mock {
        Some(name) => Box::new(settings::dummy::Dummy::new(mock_scenario(name)?)),
        None => {
            let home = Home::locate()?;
            let now = chrono::Local::now();
            Box::new(settings::real::Real {
                kept: Session::load(&home),
                vault: VaultClient::new(&home),
                idle_env: std::env::var("CLPSI_VAULT_IDLE").ok(),
                sign_out: sign_out_here,
                now: (now.timestamp_millis(), now.offset().local_minus_utc() / 60),
                home,
            })
        }
    };
    let shown = press(hooks.as_mut()).map_err(|fault| anyhow!("{}", fault.words()))?;
    print!(
        "{}",
        settings::text::write(
            &settings::draw(hooks.as_ref(), &shown.place, width),
            settings_paint()
        )
    );
    if let Some(said) = shown.said {
        println!("\n{said}");
    }
    Ok(())
}

impl keep::Keys for VaultClient {
    fn opens(&self, name: &str, secret: &str) -> bool {
        VaultClient::opens(self, name, secret)
    }
    fn put_aside(&self, name: &str) -> Result<std::path::PathBuf> {
        VaultClient::put_aside(self, name)
    }
    fn discard(&self, name: &str, aside: &std::path::Path) -> Result<()> {
        VaultClient::discard(self, name, aside)
    }
}

struct Context_ {
    home: Home,
    session: Session,
    args: apps::NodeArgs,
    dev: HashMap<String, PathBuf>,
    at_least: u32,
    /// Where a signed-in user's last applied block is written down for the
    /// command after this one (`floor_record`); known once a driver is made.
    floor_file: Option<PathBuf>,
}

fn context(options: &NodeOptions) -> Result<Context_> {
    let home = Home::locate()?;
    let mut session = Session::load(&home);
    // Another node than the one signed in to: nobody is signed in there.
    if options.api.is_some() && options.api != session.api {
        session = Session {
            api: options.api.clone(),
            ..Session::default()
        };
    }
    if options.proxy.is_some() {
        session.proxy = options.proxy.clone();
    }
    if options.cacert.is_some() {
        session.cacert = options.cacert.clone();
    }
    let api = session
        .api
        .clone()
        .ok_or_else(|| anyhow!("which node? `clpsi -a https://<node>` once: this home has no network yet, and the first is remembered"))?;
    // The first network this home is used with is remembered (with how it
    // is reached), so that `clpsi` alone works afterwards. A home that has
    // a network keeps it: another `-a` is for that run only, until somebody
    // signs in there.
    if Session::load(&home).api.is_none() {
        session.save(&home)?;
    }
    let mut dev = HashMap::new();
    for entry in &options.dev {
        let (service, dir) = entry
            .split_once('=')
            .ok_or_else(|| anyhow!("--dev takes SERVICE=DIR, not {entry}"))?;
        dev.insert(service.to_string(), PathBuf::from(dir));
    }
    let args = apps::NodeArgs {
        api,
        proxy: session.proxy.clone(),
        cacert: session.cacert.clone(),
        local: options.local,
        token: session.token.clone(),
    };
    Ok(Context_ {
        home,
        session,
        args,
        dev,
        at_least: options.at_least_block.unwrap_or(0),
        floor_file: None,
    })
}

async fn driver(context: &mut Context_) -> Result<Driver> {
    // Nobody is signed in: a guest's token for this run, where the node
    // gives one (a node that tells its callers apart is asked for it;
    // one that does not needs none, and its refusal is no failure).
    if context.session.user.is_none() && context.args.token.is_none() {
        match context.args.node()?.guest_login().await {
            Ok(token) => context.args.token = Some(token),
            Err(error) => dev_log(&format!("no guest token: {error:#}")),
        }
    }
    let node = context.args.node()?;
    let chain = match &context.session.chain {
        Some(chain) => chain.clone(),
        None => node
            .chain_id()
            .await
            .context("asking the node which network it is")?,
    };
    let apps = apps::Apps {
        engine: wasm::engine()?,
        dev: context.dev.clone(),
        node: context.args.clone(),
        home: context.home.clone(),
        running: Default::default(),
    };
    let user = context.session.user.clone().unwrap_or_default();
    let mut driver = Driver::new(
        apps,
        node,
        context.home.clone(),
        &user,
        &chain,
        context.session.key.clone(),
    );
    // A signed-in user's command starts at the block the command before
    // it was applied in, where that was a moment ago (`floor_record`).
    if !user.is_empty() {
        let file = floor_record::file(&context.home.user_dir(&chain, &user));
        context.at_least = context
            .at_least
            .max(floor_record::stated(&file, driver::now_ms()));
        context.floor_file = Some(file);
    }
    driver.terminal(0).at_least = context.at_least;
    Ok(driver)
}

/// A command's transaction was applied: says in which block (on the error
/// stream), and writes the block down for the command after this one.
fn said_applied(context: &Context_, driver: &Driver) {
    if let Some(applied) = &driver.last_applied {
        eprintln!("{}", applied_line(applied));
        if let Some(file) = &context.floor_file {
            floor_record::record(file, applied.block.number, driver::now_ms());
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    let Some(command) = cli.command else {
        let args = OpenArgs {
            app: None,
            headless: false,
            keys: String::new(),
            size: "100x30".into(),
            yes: false,
            private: false,
        };
        return open(&cli.node, args).await;
    };
    match command {
        Command::Key { command } => {
            let home = Home::locate()?;
            let vault = VaultClient::new(&home);
            match command {
                KeyCommand::Generate { name } => {
                    println!(
                        "{}",
                        vault
                            .generate(&name, &passphrase("A passphrase for the new key: ")?)?
                            .trim_end()
                    );
                }
                KeyCommand::Import { file, name } => {
                    let text = std::fs::read_to_string(&file)
                        .with_context(|| format!("reading {}", file.display()))?;
                    let name = match name {
                        Some(name) => name,
                        None => file
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("key")
                            .to_string(),
                    };
                    let public = vault.import(
                        &name,
                        &text,
                        &passphrase("A passphrase to keep the key under: ")?,
                    )?;
                    eprintln!("the key `{name}` is in the vault; its public key:");
                    println!("{}", public.trim_end());
                }
                KeyCommand::Export { name, pem, wif } => {
                    let form = if pem {
                        "pem"
                    } else if wif {
                        "wif"
                    } else {
                        ""
                    };
                    // The passphrase clpsi keeps for the key opens it, where nothing was given.
                    let kept = match std::env::var_os("CLPSI_PASSPHRASE") {
                        Some(_) => Vec::new(),
                        None => keep::Keep::locate(&home).kept(&name),
                    };
                    let text = match kept
                        .iter()
                        .find_map(|kept| vault.export(&name, kept, form).ok())
                    {
                        Some(text) => text,
                        None => {
                            vault.export(&name, &passphrase("The key's passphrase: ")?, form)?
                        }
                    };
                    println!("{}", text.trim_end());
                }
                KeyCommand::Passphrase { name } => {
                    let keep = keep::Keep::locate(&home);
                    vault.public_key(&name)?;
                    let kept = keep.kept(&name);
                    let new = new_passphrase()?;
                    if !kept
                        .iter()
                        .any(|old| vault.rewrap(&name, old, &new).is_ok())
                    {
                        vault.rewrap(&name, &passphrase("The key's passphrase now: ")?, &new)?;
                    }
                    if let Err(error) = keep.forget(&name) {
                        eprintln!("clpsi: the passphrase clpsi kept for the key `{name}` opens nothing any more, and was not removed: {error:#}");
                    }
                    eprintln!("the key `{name}` is under your passphrase now: clpsi keeps none for it, and asks for yours when the key is locked");
                }
                KeyCommand::Public { name } => println!("{}", vault.public_key(&name)?.trim_end()),
                KeyCommand::List => {
                    for name in vault.names()? {
                        println!("{name}");
                    }
                }
            }
            Ok(())
        }
        Command::SignIn {
            test_key,
            port,
            nonce,
            chain,
            root,
            json: _,
        } => test_sign_in(&test_key, port, nonce, &chain, &root),
        Command::Login {
            account,
            key,
            network: Some(network),
        } => {
            let home = Home::locate()?;
            let key = key.unwrap_or_else(|| account.clone());
            let own = Session::load(&home);
            // The home's own network, named: the ordinary sign-in, as without `--network`.
            if own.api.as_deref().map(networks::address_of).as_deref() != Some(network.as_str()) {
                println!(
                    "{}",
                    sign_in_beside(&cli.node, &home, &own, &account, &key, &network).await?
                );
                return Ok(());
            }
            let mut context = context(&cli.node)?;
            sign_in(&mut context, &account, &key).await?;
            println!("signed in as {account} on {network}");
            Ok(())
        }
        Command::Send {
            amount,
            token,
            to,
            days,
            from,
            yes,
            details,
        } => {
            let home = Home::locate()?;
            let mut dev = HashMap::new();
            for entry in &cli.node.dev {
                let (service, dir) = entry
                    .split_once('=')
                    .ok_or_else(|| anyhow!("--dev takes SERVICE=DIR, not {entry}"))?;
                dev.insert(service.to_string(), PathBuf::from(dir));
            }
            let setup = across::Setup {
                home,
                dev,
                local: cli.node.local,
            };
            if !across::send(
                &setup,
                across::SendArgs {
                    amount,
                    token,
                    to,
                    days,
                    from,
                    yes,
                    details,
                },
            )
            .await?
            {
                std::process::exit(1);
            }
            Ok(())
        }
        Command::Login {
            account,
            key,
            network: None,
        } => {
            let mut context = context(&cli.node)?;
            let key = key.unwrap_or_else(|| account.clone());
            let chain = sign_in(&mut context, &account, &key).await?;
            println!(
                "signed in as {account} on {} (network {}…)",
                context.args.api,
                &chain[..chain.len().min(16)]
            );
            Ok(())
        }
        Command::Outside { command } => {
            let home = Home::locate()?;
            let session = Session::load(&home);
            let (Some(chain), Some(user)) = (&session.chain, &session.user) else {
                bail!("sign in first: the list is an account's on a network")
            };
            let list = outside::List::of(&home, chain, user);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            match command.unwrap_or(OutsideCommand::List) {
                OutsideCommand::List => {
                    let rows = list.list();
                    if rows.is_empty() {
                        println!("no app may contact a host outside the network");
                    }
                    for row in rows {
                        println!(
                            "{}",
                            outside::allowance_text(&row.app, &row.via, &row.host, "may contact")
                        );
                    }
                }
                OutsideCommand::Allow { app, host, via } => {
                    let via = via.unwrap_or_else(|| app.clone());
                    list.set(&app, &via, &host, true, now)?;
                    println!(
                        "{}. {}",
                        outside::allowance_text(&app, &via, &host, "may contact"),
                        outside::ALLOWING_MEANS
                    );
                }
                OutsideCommand::Remove { app, host, via } => {
                    let via = via.unwrap_or_else(|| app.clone());
                    list.set(&app, &via, &host, false, now)?;
                    println!(
                        "{}",
                        outside::allowance_text(&app, &via, &host, "may no longer contact")
                    );
                }
            }
            Ok(())
        }
        Command::Logout {
            network: Some(network),
        } if Session::load(&Home::locate()?)
            .api
            .as_deref()
            .map(networks::address_of)
            .as_deref()
            != Some(network.as_str()) =>
        {
            let home = Home::locate()?;
            match networks::remove_side(&home, &network) {
                // (The key stays in the vault: the person imported it, and
                // another network's session may name it.)
                Some(session) => println!(
                    "signed out of {network} (was {})",
                    session.user.unwrap_or_default()
                ),
                None => println!("nobody was signed in on {network}"),
            }
            Ok(())
        }
        Command::Logout { .. } => sign_out_here(&Home::locate()?),
        Command::Settings(args) => {
            let words: Vec<&str> = args.words.iter().map(String::as_str).collect();
            if words == ["screens"] {
                let scenarios = match &args.look.mock {
                    Some(name) => vec![mock_scenario(name)?],
                    None => settings::dummy::Scenario::ALL.to_vec(),
                };
                let widths = args.look.width.map_or(vec![80, 120], |width| vec![width]);
                print!(
                    "{}",
                    settings::all_screens(&scenarios, &widths, settings_paint())
                );
                return Ok(());
            }
            show_settings(&args.look, |hooks| {
                let mut secret = |prompt: &str| {
                    use std::io::IsTerminal;
                    if !std::io::stdin().is_terminal() {
                        return Err(
                            "A password is asked for on the terminal: run this in one.".to_string()
                        );
                    }
                    rpassword::prompt_password(prompt).map_err(|e| e.to_string())
                };
                settings::settings(
                    hooks,
                    &words,
                    &mut settings::With {
                        yes: args.yes,
                        via: args.via.as_deref(),
                        secret: &mut secret,
                    },
                )
            })
        }
        Command::Activity(args) => {
            let words: Vec<&str> = args.words.iter().map(String::as_str).collect();
            show_settings(&args.look, |hooks| {
                let filter = settings::screens::Filter {
                    app: args.app.clone(),
                    only: settings::only_of(args.state.as_deref())?,
                    search: args.search.clone().unwrap_or_default(),
                };
                settings::activity(hooks, &words, filter)
            })
        }
        Command::Whoami => {
            for line in networks::whoami(&Home::locate()?) {
                println!("{line}");
            }
            Ok(())
        }
        Command::Describe {
            service,
            json,
            typescript,
        } => {
            let mut context = context(&cli.node)?;
            let mut driver = driver(&mut context).await?;
            let plugin = reflect::Plugin::start(&mut driver, &service)?;
            if typescript {
                print!("{}", reflect::typescript(&service, &plugin.schema));
            } else if json {
                println!("{}", psio::to_json(&plugin.schema));
            } else {
                print!("{}", reflect::describe(&service, &plugin.schema));
            }
            Ok(())
        }
        Command::Call {
            service,
            method,
            json,
            yes,
        } => {
            let mut context = context(&cli.node)?;
            let mut driver = driver(&mut context).await?;
            driver.terminal(0).unattended = Some(Unattended { approve: yes });
            driver.terminal(0).kept = own_kept(&context.home);
            let plugin = reflect::Plugin::start(&mut driver, &service)?;
            let result = plugin
                .call(
                    &mut driver,
                    &method,
                    json.as_deref().unwrap_or(""),
                    &mut VecDeque::new(),
                )
                .await?;
            // A transaction of this call was applied: in which block (on
            // the error stream, so that the result alone is on the output).
            // A later call reads its write with `--at-least-block <number>`.
            said_applied(&context, &driver);
            println!("{result}");
            Ok(())
        }
        Command::Session { service, yes } => {
            let mut context = context(&cli.node)?;
            let mut driver = driver(&mut context).await?;
            driver.terminal(0).unattended = Some(Unattended { approve: yes });
            driver.terminal(0).kept = own_kept(&context.home);
            let plugin = reflect::Plugin::start(&mut driver, &service)?;
            reflect::session(&mut driver, &plugin).await
        }
        Command::Broker { command } => {
            let mut context = context(&cli.node)?;
            let chain = chain_of(&context).await?;
            let dir = context
                .home
                .user_dir(&chain, context.session.user.as_deref().unwrap_or_default());
            match command {
                BrokerCommand::Serve => {
                    if context.session.user.is_none() {
                        bail!("a broker process is a user's: nobody is signed in on this home (a guest's session runs in its own process)");
                    }
                    let settings = settings(&cli.node, &context);
                    let network = context.args.node()?.root_host().to_string();
                    let mut driver = driver(&mut context).await?;
                    // (No terminal is attached yet, and nothing of this
                    // process's own environment is a terminal's: a
                    // passphrase comes with a terminal's hello, and so does
                    // what a terminal lends of the passphrases clpsi keeps;
                    // this process never reads or writes that store.
                    // `serve` drops the driver's own terminal.)
                    driver.note_session();
                    brokerd::serve(driver, dir, settings, network).await
                }
                BrokerCommand::Stop => {
                    println!(
                        "{}",
                        if brokerd::stop(&dir).await {
                            "the broker process ended"
                        } else {
                            "no broker process runs"
                        }
                    );
                    Ok(())
                }
                BrokerCommand::Status => {
                    println!(
                        "{}",
                        if brokerd::is_running(&dir).await {
                            "the broker process runs"
                        } else {
                            "no broker process runs"
                        }
                    );
                    Ok(())
                }
            }
        }
        Command::Vault { command } => {
            let home = Home::locate()?;
            match command {
                VaultCommand::Serve => vaultd::serve(home).await,
                VaultCommand::Stop => {
                    println!(
                        "{}",
                        if VaultClient::new(&home).stop() {
                            "the vault process ended: its keys are locked"
                        } else {
                            "no vault process runs"
                        }
                    );
                    Ok(())
                }
                VaultCommand::Status => {
                    let pid = std::fs::read_to_string(home.path("vault.pid")).unwrap_or_default();
                    match VaultClient::new(&home).is_running() {
                        true => println!("the vault process runs (pid {})", pid.trim()),
                        false => println!("no vault process runs"),
                    }
                    Ok(())
                }
            }
        }
        Command::Apps => {
            let mut context = context(&cli.node)?;
            let driver = driver(&mut context).await?;
            println!("{:<14} {:<14} {}", "APP", "CLIENT PLUGIN", "TERMINAL VIEW");
            for app in driver.apps.candidates() {
                let (plugin, view) = (driver.apps.has_plugin(&app), driver.apps.has_view(&app));
                if plugin || view {
                    println!(
                        "{app:<14} {:<14} {}",
                        if plugin { "yes" } else { "-" },
                        if view {
                            "yes: clpsi ".to_string() + &app
                        } else {
                            "-".to_string()
                        }
                    );
                }
            }
            Ok(())
        }
        Command::Open(args) => open(&cli.node, args).await,
        Command::App(words) => {
            let Some(app) = words.first() else {
                bail!("which app?")
            };
            // `clpsi <app> <command> …`: one of the app's own commands
            // (methods `cmd_<command>` of its client plugin), with the
            // files named on the line taken as chosen by the user.
            if words.len() > 1 {
                let mut context = context(&cli.node)?;
                let mut driver = driver(&mut context).await?;
                let plugin = reflect::Plugin::start(&mut driver, app)?;
                let line = plugin.command_line(&words[1], &words[2..])?;
                driver.terminal(0).unattended = Some(Unattended { approve: line.yes });
                driver.terminal(0).kept = own_kept(&context.home);
                let result = reflect::command(&mut driver, &plugin, line).await;
                said_applied(&context, &driver);
                return result;
            }
            let args = OpenArgs {
                app: Some(app.clone()),
                headless: false,
                keys: String::new(),
                size: "100x30".into(),
                yes: false,
                private: false,
            };
            open(&cli.node, args).await
        }
    }
}

/// Signs in: the node gives a token for a signed `loginSys`; remembered.
/// Returns the network's id.
async fn sign_in(context: &mut Context_, account: &str, key: &str) -> Result<String> {
    let session = sign_in_to(context, account, key).await?;
    session.save(&context.home)?;
    Ok(session.chain.unwrap_or_default())
}

/// The sign-in itself: the context's session is the signed-in one
/// afterwards, and is returned; it is saved nowhere.
async fn sign_in_to(context: &mut Context_, account: &str, key: &str) -> Result<Session> {
    let vault = VaultClient::new(&context.home);
    vault
        .public_key(key)
        .with_context(|| format!("`clpsi key import <file> {}` first", option("name", key)))?;
    // The vault process keeps a key unlocked for the clpsi that come
    // after: the passphrase is asked for when it is locked.
    if !vault.is_unlocked(key) {
        unlock(
            &vault,
            &context.home,
            key,
            &format!("The passphrase of the key `{key}`: "),
        )?;
    }
    let user = psibase::AccountNumber::from_exact(account)
        .map_err(|_| anyhow!("not an account name: {account}"))?;
    context.args.token = None;
    let node = context.args.node()?;
    let chain = node
        .chain_id()
        .await
        .context("asking the node which network it is")?;
    // No plugin and no view is part of signing in, but its signature is
    // released like every other: by the broker (of the user who signs in),
    // which is the only thing the vault is reached through.
    let mut broker = psibase_broker::broker::Broker::new(account, &chain);
    let token = node
        .login(user, |transaction| {
            let (packed, digest) = vault.prepare(key, transaction)?;
            let call = broker.sign_in(digest.to_vec()).map_err(|why| anyhow!("{why}"))?;
            Ok(VaultClient::assemble(packed, vault.sign_digest(key, &call.digest)?))
        })
        .await
        .map_err(|error| match format!("{error:#}").contains(crate::node::KEY_REFUSED) {
            // The node does not take this key for the account: not its
            // key, or no longer (replaced from the browser).
            true => anyhow!(
                "the network does not take the key `{key}` for {account}: the key was replaced; sign in again (run `clpsi` and choose Sign in). \
                 If that key never was {account}'s, it is not this account's key."
            ),
            false => error,
        })?;
    context.session.chain = Some(chain.clone());
    context.session.user = Some(account.to_string());
    context.session.token = Some(token.clone());
    context.session.key = Some(key.to_string());
    context.args.token = Some(token);
    Ok(context.session.clone())
}

/// `clpsi login <account> --network <address>`: signs in on another
/// network than the home's own, and keeps that session beside it
/// ([`networks`]). The home's own session is not touched. The node there
/// is `https://<address>`, reached as the home's own is (its certificate
/// authority, unless `--cacert` names one). What was done, in a line.
async fn sign_in_beside(
    options: &NodeOptions,
    home: &Home,
    own: &Session,
    account: &str,
    key: &str,
    network: &str,
) -> Result<String> {
    if let Some(why) = networks::fault(network) {
        bail!("`{network}`: {why}");
    }
    let session = Session {
        api: Some(networks::api_of(network)),
        proxy: None,
        cacert: options.cacert.clone().or_else(|| own.cacert.clone()),
        ..Session::default()
    };
    let args = apps::NodeArgs {
        api: networks::api_of(network),
        proxy: None,
        cacert: session.cacert.clone(),
        local: options.local,
        token: None,
    };
    // (A context of its own: `sign_in` saves the HOME's session, so what
    // it did is taken from it and saved beside, and the home's own put back.)
    let mut context = Context_ {
        home: home.clone(),
        session,
        args,
        dev: HashMap::new(),
        at_least: 0,
        floor_file: None,
    };
    // An account made in the browser signs in with a passkey, which no
    // terminal holds: said plainly, with the two commands.
    if VaultClient::new(home).public_key(key).is_err() {
        bail!("{}", networks::no_key_here(account, key, network));
    }
    let signed = match sign_in_to(&mut context, account, key).await {
        Ok(signed) => signed,
        Err(error) if format!("{error:#}").contains("does not take the key") => {
            bail!("{}", networks::key_not_the_accounts(account, key, network))
        }
        Err(error) => return Err(error.context(format!("signing in on {network}"))),
    };
    networks::save_side(home, network, &signed)?;
    Ok(format!("signed in as {account} on {network}. What you send to somebody there now arrives by itself."))
}

/// What a process that sits at the terminal knows of the passphrases
/// clpsi keeps: its own store. Nothing where a passphrase was given
/// beforehand (`$CLPSI_PASSPHRASE` wins: nothing is made, read or kept).
fn own_kept(home: &Home) -> keep::Kept {
    match std::env::var_os("CLPSI_PASSPHRASE") {
        Some(_) => keep::Kept::Nothing,
        None => keep::Kept::Own(std::sync::Arc::new(keep::Keep::locate(home))),
    }
}

/// The network's id: the home's word for it, else the node's.
async fn chain_of(context: &Context_) -> Result<String> {
    match &context.session.chain {
        Some(chain) => Ok(chain.clone()),
        None => context
            .args
            .node()?
            .chain_id()
            .await
            .context("asking the node which network it is"),
    }
}

/// What a broker process is started with, by name: what a terminal that
/// comes to it must have the same of (see `brokerd`). The session's token
/// is named by a digest of it, never itself.
fn settings(options: &NodeOptions, context: &Context_) -> Vec<brokerd::Setting> {
    let mut list = Vec::new();
    let mut put = |name: &str, value: String| {
        list.push(brokerd::Setting {
            name: name.to_string(),
            value,
        })
    };
    put("node (-a)", context.args.api.clone());
    put("--proxy", context.args.proxy.clone().unwrap_or_default());
    put("--cacert", context.args.cacert.clone().unwrap_or_default());
    put("--local", options.local.to_string());
    put(
        "signed-in user",
        context.session.user.clone().unwrap_or_default(),
    );
    put(
        "signed-in key",
        context.session.key.clone().unwrap_or_default(),
    );
    put(
        "sign-in (the session's token)",
        brokerd::token_digest(context.session.token.as_deref().unwrap_or_default()),
    );
    for (service, dir) in &context.dev {
        put(&format!("--dev {service}"), dir.display().to_string());
    }
    // What the process reads of its environment. Not the home (it is where
    // the socket is), not the passphrase (a terminal's, given with its
    // hello), not what is said per terminal.
    for (name, value) in std::env::vars() {
        if name.starts_with("CLPSI_")
            && !["CLPSI_HOME", "CLPSI_PASSPHRASE", "CLPSI_NO_BROWSER"].contains(&name.as_str())
        {
            put(&format!("${name}"), value);
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// Starts the user's broker process: this program again, with the same
/// node options, detached from this terminal. The passphrase is not in
/// its environment: each terminal gives its own.
fn start_broker(
    options: &NodeOptions,
    context: &Context_,
    dir: &std::path::Path,
) -> Result<std::process::Child> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command.args(["-a", &context.args.api]);
    if let Some(proxy) = &context.args.proxy {
        command.args(["--proxy", proxy]);
    }
    if let Some(cacert) = &context.args.cacert {
        command.args(["--cacert", cacert]);
    }
    if options.local {
        command.arg("--local");
    }
    for entry in &options.dev {
        command.args(["--dev", entry]);
    }
    command
        .args(["broker", "serve"])
        .env("CLPSI_HOME", &context.home.0)
        .env_remove("CLPSI_PASSPHRASE")
        .env_remove("CLPSI_NO_BROWSER")
        // (It says one line there when its socket is bound: `brokerd::attach` listens for it.)
        .stdout(std::process::Stdio::piped());
    // Not this terminal's: a session of its own, no controlling terminal,
    // its error stream to its log.
    brokerd::detached(&mut command, dir)?;
    command.spawn().context("starting the broker process")
}

async fn open(options: &NodeOptions, args: OpenArgs) -> Result<()> {
    let mut context = context(options)?;
    // One session is one user. Being somebody else (the home screen's `u`,
    // or a view asking the client) ends it and starts another: a new
    // broker, and new instances of every plugin and view.
    // The app to open first in a session that follows a sign-in.
    let mut then: Option<String> = None;
    loop {
        let first = then.take().or_else(|| args.app.clone());
        let network = context.args.node()?.root_host().to_string();
        let size = if args.headless {
            let (cols, rows) = args
                .size
                .split_once('x')
                .ok_or_else(|| anyhow!("--size is COLSxROWS"))?;
            (cols.parse()?, rows.parse()?)
        } else {
            tui::terminal_size()?
        };
        // A signed-in user's terminal attaches to that user's broker
        // process (started here if none runs). A guest's session, and one
        // asked to be alone (`--private`), run in this process; so does a
        // terminal the broker process cannot take now.
        let mut seat = None;
        // The passphrase this terminal lent its broker process for a key
        // from the browser: kept here when a key was put under it.
        let mut lent: Option<String> = None;
        // (`$CLPSI_PRIVATE`: `--private` for every clpsi of a script or a test run.)
        let private = args.private || std::env::var_os("CLPSI_PRIVATE").is_some();
        if !private && context.session.user.is_some() {
            let dir = context.home.user_dir(
                &chain_of(&context).await?,
                context.session.user.as_deref().unwrap_or_default(),
            );
            // (The block a command was applied in a moment ago: this terminal's floor, as a command's is.)
            let at_least = context.at_least.max(floor_record::stated(
                &floor_record::file(&dir),
                driver::now_ms(),
            ));
            // What this terminal keeps for THE SESSION'S KEY (and for no
            // other key of the vault) is lent to the broker process for
            // this connection, as a passphrase given beforehand is, with
            // a new one for a key that may come from the browser; and
            // with one given, nothing of it. The kept passphrase of
            // another key leaves this process only when the user chooses
            // that account on the sign-in screen and the broker process
            // asks for it by name (`remote.lends`, below).
            let given = std::env::var("CLPSI_PASSPHRASE").ok();
            let keep = given.is_none().then(|| keep::Keep::locate(&context.home));
            let hello = brokerd::Hello {
                version: brokerd::VERSION,
                cols: size.0,
                rows: size.1,
                app: first.clone(),
                yes: args.yes,
                // (This terminal's own word; `$CLPSI_NO_BROWSER` of its
                // process says the same as `--no-browser`.)
                headless: args.headless
                    || options.no_browser
                    || std::env::var_os("CLPSI_NO_BROWSER").is_some(),
                at_least,
                settings: settings(options, &context),
                passphrase: given,
                cwd: std::env::current_dir()
                    .ok()
                    .and_then(|dir| dir.to_str().map(str::to_string)),
                ..brokerd::Hello::default()
            };
            let hello = match &keep {
                Some(keep) => hello.lending(
                    context.session.key.as_deref(),
                    keep::lend(keep, context.session.key.as_deref()),
                ),
                None => hello,
            };
            lent = hello.fresh.clone();
            let start = || start_broker(options, &context, &dir);
            if let brokerd::Attach::Attached(mut remote) =
                brokerd::attach(&dir, hello, &start).await?
            {
                if let Some(keep) = keep {
                    // Only a key of this home's vault is answered for.
                    let vault = VaultClient::new(&context.home);
                    remote.lends(Box::new(move |name| {
                        match vault
                            .names()
                            .unwrap_or_default()
                            .iter()
                            .any(|key| key == name)
                        {
                            true => keep.kept(name),
                            false => Vec::new(),
                        }
                    }));
                }
                seat = Some(tui::Seat::Remote(remote));
            }
        }
        let seat = match seat {
            Some(seat) => seat,
            None => {
                let mut driver = driver(&mut context).await?;
                if args.yes {
                    driver.terminal(0).unattended = Some(Unattended { approve: true });
                }
                driver.attend();
                driver.terminal(0).kept = own_kept(&context.home);
                // The apps the home screen lists: those with a terminal view.
                let available: Vec<String> = match &args.app {
                    Some(_) => Vec::new(),
                    None => driver
                        .apps
                        .candidates()
                        .into_iter()
                        .filter(|app| driver.apps.has_view(app))
                        .collect(),
                };
                let mut seat =
                    tui::Seat::local(driver, first.as_deref(), available, &network, size)?;
                if let (true, tui::Seat::Local(app, _)) = (args.headless, &mut seat) {
                    // Nobody is at this screen: no browser is opened for a
                    // sign-in. The terminal's own, as in a broker process.
                    app.headless = Some(true);
                }
                seat
            }
        };
        let outcome = if args.headless {
            tui::headless(seat, &args.keys).await?
        } else {
            tui::interactive(seat).await?
        };
        match outcome {
            tui::Outcome::Quit => return Ok(()),
            tui::Outcome::Lost(why) => {
                // The broker process is gone (the user said to go on: Enter
                // on its notice) or did not take this terminal: said, and
                // an attended terminal starts over, which starts another.
                eprintln!("clpsi: {why}");
                if args.headless {
                    bail!("{why}");
                }
            }
            tui::Outcome::Follow(why) => {
                // The home has one session, and another terminal changed
                // it: this terminal goes on as what the home now says
                // (signed out: the signed-out landing page).
                eprintln!("clpsi: {why}");
                if !args.headless {
                    context = self::context(options)?;
                }
            }
            tui::Outcome::Switch(Some(account)) => {
                // The account's key was put in the vault, by the broker
                // process, under the passphrase this terminal lent: it is
                // kept here, now.
                if crate::signin::take_lent_used() {
                    let kept = lent
                        .as_deref()
                        .map(|lent| keep::Keep::locate(&context.home).keep(&account, lent));
                    if matches!(kept, Some(Ok(_))) {
                        dev_log(&format!("the passphrase lent to the broker process is kept now, for the key `{account}`"));
                    }
                    match kept {
                        Some(Ok(keep::Place::File)) => crate::signin::set_in_file(),
                        Some(Ok(keep::Place::System)) => {}
                        Some(Err(error)) => eprintln!("clpsi: the passphrase of {account}'s key could not be kept ({error:#}): when the vault has locked the key, sign in with your browser again"),
                        None => {}
                    }
                }
                // The terminal is the user's again here: the passphrase is
                // asked on it, as `clpsi login` asks.
                sign_in(&mut context, &account, &account).await?;
                eprintln!("signed in as {account}");
                if crate::signin::take_in_file() {
                    eprintln!("clpsi: {}", keep::FILE_NOTICE);
                }
                then = crate::signin::take_then();
            }
            tui::Outcome::Switch(None) => {
                forget_key_of(&context.home, context.session.key.as_deref());
                context.session.user = None;
                context.session.token = None;
                context.session.key = None;
                context.session.save(&context.home)?;
                context.args.token = None;
                eprintln!("signed out");
            }
        }
        if args.headless {
            // A script's keys were for the session that ended.
            return Ok(());
        }
    }
}

/// `clpsi sign-in --test-key`: the terminal's half of the browser sign-in
/// as the sign-in page's own tests need it. Two JSON lines: the link and
/// code; then the record that arrived (its private key as its public key),
/// or why it was refused.
fn test_sign_in(
    key: &std::path::Path,
    port: u16,
    nonce: Option<String>,
    chain: &str,
    root: &str,
) -> Result<()> {
    use p256::pkcs8::DecodePrivateKey;
    if std::env::var("CLPSI_TEST_SIGN_IN").as_deref() != Ok("1") {
        bail!("`clpsi sign-in --test-key` is for tests of the sign-in page: it signs nothing in. Set CLPSI_TEST_SIGN_IN=1 to run it.");
    }
    let text =
        std::fs::read_to_string(key).with_context(|| format!("reading {}", key.display()))?;
    let text = text.trim();
    let secret = if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        let bytes: Vec<u8> = (0..32)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        p256::SecretKey::from_slice(&bytes).map_err(|_| anyhow!("not a P-256 private key"))?
    } else {
        p256::SecretKey::from_pkcs8_pem(text).map_err(|_| {
            anyhow!("the test key is a P-256 private key: PKCS #8 PEM, or 64 hex digits")
        })?
    };
    let nonce = match nonce {
        Some(nonce) => handoff::unb64(&nonce)?,
        None => handoff::random(16)?,
    };
    let offer = handoff::Offer {
        secret,
        nonce,
        port,
    };
    let listener = handoff::Listener::start(port, &offer.nonce)?;
    println!(
        "{}",
        serde_json::json!({ "link": offer.link(root), "code": offer.code(), "port": listener.port, "nonce": handoff::b64(&offer.nonce) })
    );
    let wait = std::env::var("CLPSI_SIGNIN_TIMEOUT_S")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300);
    let Ok(delivery) = listener
        .deliveries
        .recv_timeout(std::time::Duration::from_secs(wait))
    else {
        println!(
            "{}",
            serde_json::json!({ "ok": false, "error": "no browser reached this terminal in time" })
        );
        std::process::exit(2);
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let opened = offer.open(&delivery.sealed).and_then(|record| {
        handoff::check(&record, chain, now)?;
        // The key as the vault's own module reads it: its public key.
        let mut vault = psibase_vault::Vault::new();
        let sealed = vault.handle(&psibase_vault::Request {
            method: psibase_vault::method::SEAL.to_string(),
            name: "test".to_string(),
            passphrase: "test".to_string(),
            text: record.private_key.clone(),
            entropy: handoff::random(60)?,
            ..Default::default()
        });
        match sealed.error {
            Some(error) => bail!("the record's key is not one the vault takes: {error}"),
            None => {
                // The account's key roots, as the vault's module reads them: their PUBLIC halves.
                let roots = match record.roots_for_the_vault() {
                    None => None,
                    Some(text) => {
                        let taken = vault.handle(&psibase_vault::Request {
                            method: psibase_vault::method::ROOTS_HOLD.to_string(),
                            name: "test".to_string(),
                            text,
                            ..Default::default()
                        });
                        match taken.error {
                            Some(error) => bail!(
                                "the record's key roots are not ones the vault takes: {error}"
                            ),
                            None => Some(
                                taken
                                    .bytes
                                    .iter()
                                    .map(|b| format!("{b:02x}"))
                                    .collect::<String>(),
                            ),
                        }
                    }
                };
                Ok((record, sealed.text, roots))
            }
        }
    });
    match opened {
        Ok((record, public, roots)) => {
            let _ = delivery
                .verdict
                .send(Ok((record.account.clone(), root.to_string())));
            println!(
                "{}",
                serde_json::json!({ "ok": true, "v": record.v, "chain": record.chain, "account": record.account,
                    "keyType": record.key_type, "publicKey": public, "expires": record.expires, "publicRoots": roots })
            );
        }
        Err(error) => {
            let _ = delivery.verdict.send(Err(format!("{error:#}")));
            println!(
                "{}",
                serde_json::json!({ "ok": false, "error": format!("{error:#}") })
            );
        }
    }
    // The tab is answered before the listener goes.
    std::thread::sleep(std::time::Duration::from_millis(300));
    Ok(())
}

/// What `clpsi call` says of a transaction it sent, on the error stream:
/// the block the transaction is in, which the node's reply named.
fn applied_line(applied: &driver::LastApplied) -> String {
    format!("clpsi: applied in block {}", applied.block.number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_names_the_block_of_its_transaction() {
        let block = psibase_client_plugin::stamp::Stamp {
            number: 58,
            id: "ab".repeat(32),
        };
        assert_eq!(
            applied_line(&driver::LastApplied { block }),
            "clpsi: applied in block 58"
        );
    }

    /// Every option whose value a program makes (or that may otherwise
    /// begin with "-"), each with a value that begins with "-", in both
    /// forms: `--option value` and `--option=value`.
    #[test]
    fn a_value_that_begins_with_a_dash_is_a_value() {
        let parsed = |words: &[&str]| {
            Cli::try_parse_from(words)
                .unwrap_or_else(|error| panic!("{words:?}: {error}"))
                .command
                .expect("a command")
        };
        // A nonce: base64url of 16 bytes (the one that was refused).
        const NONCE: &str = "-NcEW7lKfxP_P3ckI_3E0A";
        for words in [
            [
                "clpsi",
                "sign-in",
                "--test-key",
                "k.pem",
                "--port",
                "4000",
                "--nonce",
                NONCE,
            ]
            .as_slice(),
            [
                "clpsi",
                "sign-in",
                "--test-key",
                "k.pem",
                "--port",
                "4000",
                &option("nonce", NONCE),
            ]
            .as_slice(),
            // (An option after it is still an option.)
            [
                "clpsi",
                "sign-in",
                "--nonce",
                NONCE,
                "--test-key",
                "k.pem",
                "--port",
                "4000",
                "--json",
            ]
            .as_slice(),
        ] {
            let Command::SignIn {
                nonce, port, json, ..
            } = parsed(words)
            else {
                panic!("{words:?}")
            };
            assert_eq!((nonce.as_deref(), port), (Some(NONCE), 4000), "{words:?}");
            assert_eq!(json, words.contains(&"--json"), "{words:?}");
        }
        for words in [
            [
                "clpsi",
                "sign-in",
                "--test-key",
                "k.pem",
                "--port",
                "4000",
                "--chain",
                "-c0ffee",
            ]
            .as_slice(),
            [
                "clpsi",
                "sign-in",
                "--test-key",
                "k.pem",
                "--port",
                "4000",
                "--chain=-c0ffee",
            ]
            .as_slice(),
        ] {
            let Command::SignIn { chain, .. } = parsed(words) else {
                panic!("{words:?}")
            };
            assert_eq!(chain, "-c0ffee", "{words:?}");
        }
        // A key's name: letters, digits, - and _ (`vaultd::key_name`).
        for words in [
            ["clpsi", "login", "alice", "--key", "-k_1"].as_slice(),
            ["clpsi", "login", "alice", "--key=-k_1"].as_slice(),
        ] {
            let Command::Login { account, key, .. } = parsed(words) else {
                panic!("{words:?}")
            };
            assert_eq!(
                (account.as_str(), key.as_deref()),
                ("alice", Some("-k_1")),
                "{words:?}"
            );
        }
        for words in [
            ["clpsi", "key", "import", "a.pem", "--name", "-k_1"].as_slice(),
            ["clpsi", "key", "import", "a.pem", "--name=-k_1"].as_slice(),
            ["clpsi", "key", "import", "--name", "-k_1", "a.pem"].as_slice(),
        ] {
            let Command::Key {
                command: KeyCommand::Import { file, name },
            } = parsed(words)
            else {
                panic!("{words:?}")
            };
            assert_eq!(
                (file, name.as_deref()),
                (PathBuf::from("a.pem"), Some("-k_1")),
                "{words:?}"
            );
        }
        // The keys of a headless run: the first may be the key "-".
        for words in [
            ["clpsi", "open", "tokens", "--headless", "--keys", "- dump"].as_slice(),
            ["clpsi", "open", "tokens", "--headless", "--keys=- dump"].as_slice(),
        ] {
            let Command::Open(args) = parsed(words) else {
                panic!("{words:?}")
            };
            assert_eq!(
                (args.keys.as_str(), args.headless, args.app.as_deref()),
                ("- dump", true, Some("tokens")),
                "{words:?}"
            );
        }
        // What is not a value is still refused: an option nobody defined.
        assert!(Cli::try_parse_from([
            "clpsi",
            "sign-in",
            "--test-key",
            "k.pem",
            "--port",
            "4000",
            "-N"
        ])
        .is_err());
    }

    /// A command clpsi shows a person carries such a value as ONE word.
    #[test]
    fn a_command_clpsi_shows_carries_an_option_and_its_value_as_one_word() {
        assert_eq!(option("name", "-k_1"), "--name=-k_1");
        assert_eq!(
            option("nonce", "-NcEW7lKfxP_P3ckI_3E0A"),
            "--nonce=-NcEW7lKfxP_P3ckI_3E0A"
        );
        // And that word is read back as the option's value.
        let shown = [
            "clpsi".to_string(),
            "key".into(),
            "import".into(),
            "a.pem".into(),
            option("name", "-k_1"),
        ];
        let Some(Command::Key {
            command: KeyCommand::Import { name, .. },
        }) = Cli::try_parse_from(shown).unwrap().command
        else {
            panic!()
        };
        assert_eq!(name.as_deref(), Some("-k_1"));
    }
}

fn main() {
    let cli = Cli::parse();
    if cli.node.no_browser {
        std::env::set_var("CLPSI_NO_BROWSER", "1");
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    if let Err(error) = runtime.block_on(run(cli)) {
        eprintln!("clpsi: {error:#}");
        std::process::exit(1);
    }
}
