//! psicl: the interactive terminal client for psibase.
//!
//! It is the second host of an app's client side (the first is a browser):
//! it loads the app's client plugin and its terminal view, both plain wasm
//! modules, carries every message between them as a broker, and gives them
//! the network, the user's keys and the terminal.
//!
//! ```text
//! psicl -a https://psibase.example key import alice.pem --name alice
//! psicl -a https://psibase.example login alice
//! psicl tokens                                   the wallet, full screen
//! psicl describe tokens                          its client plugin's methods, events, tables
//! psicl call tokens balances '{"page":{"first":10}}'
//! psicl call tokens send '{"token":1,"to":"bob","amount":"5","memo":"","require_ack":false}' --yes
//! ```

mod across;
mod appkeys;
mod apps;
mod background;
mod brokerd;
mod checker;
mod checkers;

mod config;
mod driver;
mod earlier;
mod events;
mod files;
mod floor_record;
mod handoff;
mod keep;
mod lock;
mod networks;
mod node;
mod outside;
mod pql;
mod reflect;
mod refusal;
mod screen;
mod sealed_modules;
mod sealed_run;
mod signin;
mod told;
mod tui;
mod vaultd;
mod views;
mod wasm;

use anyhow::{anyhow, bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use config::{Home, Session};
use driver::renewal::KeyTrial;
use driver::{Driver, Unattended};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use vaultd::VaultClient;

/// A line for the developer: what modules log, what the broker refused.
/// To the file `$PSICL_LOG`, if it is set (the terminal is the app's).
pub fn dev_log(line: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("PSICL_LOG") {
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
    name = "psicl",
    version,
    about = "The interactive terminal client for psibase"
)]
struct Cli {
    #[command(flatten)]
    node: NodeOptions,
    /// None: psicl's home screen, the apps there are.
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
    /// A certificate authority to trust besides the system's: the
    /// directory that holds its `ca.pem`, or a PEM file. For a network
    /// whose certificate is signed by an authority of its own.
    #[arg(long, global = true, value_name = "DIR_OR_FILE", env = "PSIBASE_CA")]
    ca: Option<String>,
    /// Read no earlier than this block: an answer the node gives as of an
    /// earlier one is asked for again (for a moment) until it is of this
    /// block or later. What `psicl call` prints as "applied in block N"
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
// where psicl itself writes such a command for a person to run, it writes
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
    /// Send tokens to somebody on another network: psicl send 10 psi to bob@closed.localhost
    Send {
        amount: String,
        /// The token: what it is called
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
    /// FOR TESTS of the sign-in page (refused unless PSICL_TEST_SIGN_IN=1):
    /// the real listener and unsealing of the browser sign-in, with a
    /// GIVEN one-time key and port; what arrives is written as JSON, and
    /// nothing touches the vault or a node
    SignIn {
        /// The one-time private key (P-256): a PKCS #8 PEM file
        #[arg(long)]
        test_key: PathBuf,
        /// The port on 127.0.0.1 to listen on (1024 to 65535)
        #[arg(long)]
        port: u16,
        /// The nonce, base64url of 16 bytes (default: a random one)
        #[arg(long, allow_hyphen_values = true)]
        nonce: Option<String>,
        /// The account the sign-in is for: part of the code, and the one account a record is taken for
        #[arg(long)]
        account: String,
        /// The machine's name the link carries (default: this machine's)
        #[arg(long)]
        machine: Option<String>,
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
    /// Background transactions: the apps that asked to send with no press from you, and your switch for each on this network
    Background {
        #[command(subcommand)]
        command: Option<BackgroundCommand>,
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
    /// The code each of the network's key checkers holds now, as the node named with -a lists it (nothing this terminal remembers is read): psicl -a https://psibase.example checkers
    Checkers {
        /// One checker account: the hash of its code alone, 64 hex digits
        account: Option<String>,
    },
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
    /// Open an app, full screen (no app: the home screen)
    Open(OpenArgs),
    /// `psicl <app>` opens the app
    #[command(external_subcommand)]
    App(Vec<String>),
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
    /// Run the signed-in user's broker process (psicl starts it itself
    /// when a terminal is opened and none runs)
    Serve,
    /// End it: a terminal attached to it says so
    Stop,
    /// Whether it runs
    Status,
}

#[derive(Subcommand)]
enum VaultCommand {
    /// Run the vault (psicl starts it itself when a key is first needed)
    Serve,
    /// End it: every key is locked until its passphrase is given again
    Stop,
    /// Whether it runs, and its lock
    Status,
    /// Unlock it with its password, asked for here (the first time: choose one)
    Unlock {
        /// The password is one line of standard input (for tests; a person is asked at the terminal)
        #[arg(long)]
        password_stdin: bool,
    },
    /// Lock it now
    Lock,
    /// Another password in place of the vault's (asked for here; the vault unlocked)
    Password,
    /// The seconds with nothing asked after which it locks (the vault unlocked)
    Idle { seconds: u64 },
    /// Drop the vault's password and what it holds in memory, for a password nobody has (the keys' files stay)
    Reset,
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
enum BackgroundCommand {
    /// Show the apps that asked, whether it is on for each, and what each said it is for (the default)
    List,
    /// Switch it on for an app that asked: it sends its own transactions with no press from you, while it is open, and you are told of each
    On {
        /// The app
        app: String,
    },
    /// Take that back: the app sends only what you ask it for
    Off {
        /// The app
        app: String,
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
        /// The vault's password is one line of standard input (for tests; a person is asked at the terminal)
        #[arg(long)]
        password_stdin: bool,
    },
    /// Put a key under a passphrase of your own. A key that came from the
    /// browser is kept under one psicl made and keeps for you; after
    /// this, psicl keeps none for the key and asks for yours. The new
    /// passphrase is asked for on the terminal (or, where the input is
    /// not a terminal, read as one line of it); never an argument.
    Passphrase { name: String },
    /// A key's public key
    Public { name: String },
    /// The keys in the vault
    List,
}

/// An option and its value as psicl writes them in a command it shows a
/// person: one word, `--name=value`, which is read as that option's value
/// whatever the value begins with (a value that begins with "-", written
/// as a second word, is an option to most parsers).
fn option(name: &str, value: &str) -> String {
    format!("--{name}={value}")
}

/// The vault's passphrase: `$PSICL_PASSPHRASE`, or asked for on the terminal.
fn passphrase(prompt: &str) -> Result<String> {
    if let Ok(passphrase) = std::env::var("PSICL_PASSPHRASE") {
        return Ok(passphrase);
    }
    Ok(rpassword::prompt_password(prompt)?)
}

/// Unlocks the key `key` of the vault: with the passphrase given
/// beforehand; else with the one psicl keeps for it, silently; and only
/// where there is none, or it does not open the key, with one asked for.
fn unlock(vault: &VaultClient, home: &Home, key: &str, prompt: &str) -> Result<()> {
    unlock_vault_here(vault)?;
    if let Ok(passphrase) = std::env::var("PSICL_PASSPHRASE") {
        return vault.unlock(key, &passphrase);
    }
    if keep::unlock_with(vault, key, &keep::Keep::locate(home).kept(key)) {
        return Ok(());
    }
    vault.unlock(key, &rpassword::prompt_password(prompt)?)
}

/// What was taken in while the vault was locked, SHOWN to whoever just
/// unlocked it: a sign-in they did not make is seen here.
fn say_taken(status: &vaultd::Status) {
    let (dropped, more) = vaultd::listed(&status.dropped, "accounts whose key roots were dropped,");
    for account in dropped {
        eprintln!("psicl: the key roots this vault held for the account {account} could not be opened and were dropped. Its signing key is kept. Sign in to it again through the browser (`psicl login`) to have its sealed data readable here.");
    }
    if let Some(more) = more {
        eprintln!("psicl: {more}");
    }
    let (taken, more) = vaultd::listed(
        &status.taken,
        "accounts for which keys were taken in while the vault was locked,",
    );
    for taken in taken {
        let when = chrono::DateTime::from_timestamp(taken.when as i64, 0)
            .map(|at| {
                at.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        eprintln!("psicl: while the vault was locked, keys were taken in for the account {} ({when}). If that was not you, `psicl logout` it and replace that account's key.", taken.account);
    }
    if let Some(more) = more {
        eprintln!("psicl: {more}");
    }
}

/// A new vault password, typed twice.
fn new_vault_password() -> Result<String> {
    let first = rpassword::prompt_password(format!(
        "A password for this terminal's vault (at least {} characters): ",
        lock::MIN_PASSWORD
    ))?;
    if first.chars().count() < lock::MIN_PASSWORD {
        bail!(
            "a vault password is at least {} characters: nothing was changed",
            lock::MIN_PASSWORD
        );
    }
    if rpassword::prompt_password("Once more: ")? != first {
        bail!("the two were not the same: nothing was changed");
    }
    Ok(first)
}

/// The vault unlocked BY THE PERSON AT THIS TERMINAL: its password is
/// asked for here (the first time, chosen here), never read from a file
/// or a variable. Where nobody is at a terminal, a locked vault stays
/// locked and the one refusal says what to do.
pub(crate) fn unlock_vault_here(vault: &VaultClient) -> Result<()> {
    use std::io::IsTerminal;
    let status = vault.status()?;
    if !status.locked {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        bail!(
            "{}",
            if status.password_set {
                lock::LOCKED
            } else {
                lock::NO_PASSWORD
            }
        );
    }
    if !status.password_set {
        eprintln!("This terminal's vault has no password yet. It locks itself when you are away, and this password unlocks it. psicl does not keep it anywhere.");
        vault.set_password("", &new_vault_password()?)?;
        eprintln!("{}", lock::WHILE_UNLOCKED);
        return Ok(());
    }
    loop {
        match vault.unlock_vault(&rpassword::prompt_password("The vault's password: ")?) {
            Ok(status) => {
                say_taken(&status);
                eprintln!("{}", lock::WHILE_UNLOCKED);
                return Ok(());
            }
            Err(error) => {
                eprintln!("psicl: {error:#}");
                let wait = vault.status()?.wait;
                if wait > 8 {
                    bail!("the vault stays locked (the next try is taken in {wait} s)");
                }
                std::thread::sleep(std::time::Duration::from_secs(wait));
            }
        }
    }
}

/// The vault's password FOR ONE EXPORT: typed at this terminal (a locked
/// vault is unlocked first, as for anything), or one line of standard
/// input where the command says so. Nobody at a terminal and no line
/// given: no export.
fn export_password(vault: &VaultClient, password_stdin: bool) -> Result<String> {
    use std::io::IsTerminal;
    if password_stdin {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        return Ok(line.trim_end_matches(['\n', '\r']).to_string());
    }
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        bail!("a key is written out only with the vault's password, asked for every time: run this at a terminal");
    }
    unlock_vault_here(vault)?;
    Ok(rpassword::prompt_password(
        "The vault's password (asked for at every export): ",
    )?)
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
/// the passphrase psicl kept for its key is removed, and the key it
/// opened, which nobody can open any more, is deleted from the vault. A
/// key under a passphrase the user typed stays, as before. What REMAINS
/// on this machine (a store that did not let go of the passphrase; the
/// key's file, then kept and put aside) is said to the user, on the
/// terminal: not only in the developer's log.
fn forget_key_of(home: &Home, key: Option<&str>) {
    let Some(key) = key else { return };
    for line in keep::sign_out(&keep::Keep::locate(home), &VaultClient::new(home), key) {
        eprintln!("psicl: {line}");
    }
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
    context_in(Home::locate()?, options)
}

/// [`context`], on the home `home`.
fn context_in(home: Home, options: &NodeOptions) -> Result<Context_> {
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
    if options.ca.is_some() {
        session.ca = options.ca.clone();
    }
    let api = session
        .api
        .clone()
        .ok_or_else(|| anyhow!("which node? `psicl -a https://<node>` once: this home has no network yet, and the first is remembered"))?;
    let args = apps::NodeArgs {
        api,
        proxy: session.proxy.clone(),
        ca: session.ca.clone(),
        local: options.local,
        token: node::Held::of(session.token.clone()),
    };
    // The first network this home is used with is remembered (with how it
    // is reached), so that `psicl` alone works afterwards. A home that has
    // a network keeps it: another `-a` is for that run only, until somebody
    // signs in there. ONLY WHAT MAKES A NODE IS REMEMBERED: an address
    // psicl refuses (or an authority it cannot read) would be the home's
    // network from then on, and every `psicl` after it refused in the same
    // words, whatever it was asked.
    if Session::load(&home).api.is_none() {
        args.node()?;
        session.save(&home)?;
    }
    let mut dev = HashMap::new();
    for entry in &options.dev {
        let (service, dir) = entry
            .split_once('=')
            .ok_or_else(|| anyhow!("--dev takes SERVICE=DIR, not {entry}"))?;
        dev.insert(service.to_string(), PathBuf::from(dir));
    }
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
            Ok(token) => context.args.token = node::Held::of(Some(token)),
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
    let apps = apps::Apps::at(
        wasm::engine()?,
        context.dev.clone(),
        context.args.clone(),
        context.home.clone(),
    );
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

/// A COMMAND'S RUN IS OVER (`psicl call`, `psicl <app> <command>`), and
/// what it came to is `result`. WHAT IS KNOWN OF THE TRANSACTIONS THAT WERE
/// SENT WHILE IT RAN ([`Driver::known`]) is said and written down here,
/// THE SAME WHETHER THE COMMAND WAS ANSWERED OR FAILED, and a failed run's
/// exit status is made of that same value:
///   - one WAS APPLIED: in which block, on the error stream (so that the
///     result alone is on the output), and the block is written down for
///     the command after this one (`floor_record`; `floor_file`: where,
///     for a signed-in user). A later call reads its write with
///     `--at-least-block <number>`;
///   - the command FAILED and the outcome of one is not known: that is
///     said too;
///   - one sent in the background that the network has not answered is
///     said, not waited for ([`Driver::run_ended`]);
///   - the command FAILED: its error, with the status the process ends in
///     ([`Failed`]: [`driver::Known::failed_status`]). A command that was
///     answered is handed its answer: the run ends 0 whatever was sent.
fn command_ended<T>(
    floor_file: Option<&std::path::Path>,
    driver: &mut Driver,
    result: Result<T>,
) -> Result<T> {
    let known = driver.known();
    let how = match &result {
        Ok(_) => Run::Answered,
        Err(why) if ended_at_the_hold(why) => Run::AtTheHold,
        Err(_) => Run::Failed,
    };
    for line in said_of_the_sent(&known, how) {
        (driver.to_error_stream)(&line);
    }
    if let (Some(file), Some(block)) = (floor_file, known.block()) {
        floor_record::record(file, block, driver::now_ms());
    }
    driver.run_ended();
    result.map_err(|why| {
        anyhow::Error::new(Failed {
            status: known.failed_status(),
            why,
        })
    })
}

/// A `psicl send`'S RUN IS OVER, and what it came to is `ended`. IT ENDS
/// BY A COMMAND'S RULE ([`command_ended`]), of the transactions that were
/// sent while it ran on the network it leaves from
/// ([`across::Ended::known`]). What its run says of them on the error
/// stream, a line each, and how the process ends:
///   - it came to its end: status 0, and none of those lines;
///   - IT DID NOT: what a failed command's run says of them
///     ([`said_of_the_sent`]: that function, those lines), and a failed
///     command's status of that same value ([`across::failed_end`]),
///     WHETHER IT FAILED IN WORDS OF ITS OWN (`Err`: [`Failed`], with the
///     status) OR SAID WHY AS IT WENT (`Ok`: the status), as one does
///     that said "Sent" and was not delivered on the other network. AN
///     UNKNOWN OUTCOME IS SAID BY THE RUN AFTER AN END AT THE HOLD TOO: a
///     refusal of the send itself has none of the hold's words in it
///     where something was sent ([`across::Refused`]).
///
/// No block is written down for the command after this one: a send that
/// comes to its end writes none.
fn send_ended(ended: across::Ended) -> (Vec<String>, Result<i32>) {
    let across::Ended { came, known } = ended;
    if matches!(came, Ok(true)) {
        return (Vec::new(), Ok(0));
    }
    let status = across::failed_end(&known).status;
    let came = match came {
        Ok(_) => Ok(status),
        Err(why) => Err(anyhow::Error::new(Failed { status, why })),
    };
    (said_of_the_sent(&known, Run::Failed), came)
}

/// HOW A COMMAND'S RUN ENDED, for what the run says of the transactions
/// that were sent while it ran ([`said_of_the_sent`]).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Run {
    /// The command was answered.
    Answered,
    /// It failed, and its failure's words say nothing of a transaction.
    Failed,
    /// It ended at the hold: the failure's own words say what is known of
    /// the transactions ([`driver::Driver::not_live`]).
    AtTheHold,
}

/// Whether a command's failure is the end at the hold: a failure of the
/// kind `not-live`.
fn ended_at_the_hold(why: &anyhow::Error) -> bool {
    across::is_kind(&format!("{why:#}"), psibase_client_plugin::kind::NOT_LIVE)
}

/// A COMMAND THAT FAILED, and the exit status its run ends in
/// ([`driver::status`]). Its words are the failure's own.
#[derive(Debug)]
struct Failed {
    status: i32,
    why: anyhow::Error,
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.why)
    }
}

impl std::error::Error for Failed {}

/// THE EXIT STATUS OF A RUN THAT ENDED WITH `error`: a failed command's
/// own ([`Failed`]); of every other failure, the plain one.
fn status_of(error: &anyhow::Error) -> i32 {
    error
        .downcast_ref::<Failed>()
        .map_or(driver::status::FAILED, |failed| failed.status)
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
            unlock_vault_here(&vault)?;
            match command {
                KeyCommand::Generate { name } => {
                    let public =
                        vault.generate(&name, &passphrase("A passphrase for the new key: ")?)?;
                    println!("{}", public.printed()?.trim_end());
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
                    // (Whether its text is printed is asked BEFORE the line that announces it.)
                    let public = public.printed()?;
                    eprintln!("the key `{name}` is in the vault; its public key:");
                    println!("{}", public.trim_end());
                }
                KeyCommand::Export {
                    name,
                    pem,
                    wif,
                    password_stdin,
                } => {
                    let form = if pem {
                        "pem"
                    } else if wif {
                        "wif"
                    } else {
                        ""
                    };
                    // THE VAULT'S PASSWORD, EVERY TIME, though the vault is unlocked: a key in clear is what the
                    // password stands in front of. Asked of the person here; never kept, never from a variable.
                    let password = export_password(&vault, password_stdin)?;
                    // The passphrase psicl keeps for the key opens it, where nothing was given. (Which one opens
                    // it is asked first: the export itself is tried ONCE, so that a wrong password is one wrong try.)
                    let kept = match std::env::var_os("PSICL_PASSPHRASE") {
                        Some(_) => None,
                        None => keep::Keep::locate(&home)
                            .kept(&name)
                            .into_iter()
                            .find(|kept| vault.opens(&name, kept)),
                    };
                    let text = match kept {
                        Some(kept) => vault.export(&name, &kept, form, &password)?,
                        None => vault.export(
                            &name,
                            &passphrase("The key's passphrase: ")?,
                            form,
                            &password,
                        )?,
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
                        eprintln!("psicl: the passphrase psicl kept for the key `{name}` opens nothing any more, and was not removed: {error:#}");
                    }
                    eprintln!("the key `{name}` is under your passphrase now: psicl keeps none for it, and asks for yours when the key is locked");
                }
                KeyCommand::Public { name } => {
                    println!("{}", vault.public_key(&name)?.printed()?.trim_end())
                }
                KeyCommand::List => {
                    let all = vault.names()?;
                    let (names, more) = vaultd::listed(&all, "keys");
                    for name in names {
                        println!("{name}");
                    }
                    if let Some(more) = more {
                        eprintln!("psicl: {more}");
                    }
                }
            }
            Ok(())
        }
        Command::SignIn {
            test_key,
            port,
            nonce,
            account,
            machine,
            chain,
            root,
            json: _,
        } => test_sign_in(&test_key, port, nonce, &account, machine, &chain, &root),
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
                own: None,
            };
            let ended = across::send(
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
            .await;
            let (said, came) = send_ended(ended);
            for line in said {
                eprintln!("psicl: {line}");
            }
            // (One that said why as it went has no more words: the
            // process ends in its status here.)
            match came? {
                0 => Ok(()),
                status => std::process::exit(status),
            }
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
        Command::Background { command } => {
            let home = Home::locate()?;
            let session = Session::load(&home);
            let (Some(chain), Some(user)) = (&session.chain, &session.user) else {
                bail!("sign in first: the switches are an account's on a network")
            };
            let switches = background::Switches::of(&home, chain, user);
            for line in background_command(&switches, command, driver::now_ms())? {
                println!("{line}");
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
        Command::Logout { .. } => {
            let home = Home::locate()?;
            let mut session = Session::load(&home);
            forget_key_of(&home, session.key.as_deref());
            session.user = None;
            session.token = None;
            session.key = None;
            session.save(&home)?;
            Ok(())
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
                .await;
            // (Answered or failed: what is known of its transactions is
            // said and written down, and a failed run's status is made.)
            let result = command_ended(context.floor_file.as_deref(), &mut driver, result)?;
            println!("{result}");
            Ok(())
        }
        Command::Session { service, yes } => {
            let mut context = context(&cli.node)?;
            let mut driver = driver(&mut context).await?;
            driver.terminal(0).unattended = Some(Unattended { approve: yes });
            driver.terminal(0).kept = own_kept(&context.home);
            let plugin = reflect::Plugin::start(&mut driver, &service)?;
            let result = reflect::session(&mut driver, &plugin).await;
            driver.run_ended();
            result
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
                    // what a terminal lends of the passphrases psicl keeps;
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
                    let vault = VaultClient::new(&home);
                    // A process that runs on, or may, is this command's
                    // failure: said in words, with status 1.
                    match vault.stop().said(vault.pid()) {
                        Ok(line) => println!("{line}"),
                        Err(why) => bail!("{why}"),
                    }
                    Ok(())
                }
                VaultCommand::Status => {
                    let vault = VaultClient::new(&home);
                    match vault.found() {
                        vaultd::Found::Answers => {
                            // The process's number as psicl takes it wherever it reads the home's
                            // `vault.pid` (`VaultClient::pid`: a number, or none). No text of that file
                            // is printed.
                            match vault.pid() {
                                Some(pid) => println!("the vault process runs (pid {pid})"),
                                None => println!("the vault process runs"),
                            }
                            let status = vault.status()?;
                            match (status.password_set, status.locked) {
                                (false, _) => println!("{}", lock::NO_PASSWORD),
                                (true, true) => println!("locked ({} taken in while locked)", status.taken_locked),
                                (true, false) => println!("unlocked: locks in {} s with nothing asked (idle time {} s). {}", status.left, status.idle, lock::WHILE_UNLOCKED),
                            }
                            if status.wrong > 0 {
                                println!(
                                    "{} wrong tries at its password since the last unlock",
                                    status.wrong
                                );
                            }
                            let (taken, more) =
                                vaultd::listed(&status.taken, "taken in while locked,");
                            for taken in taken {
                                println!("taken in while locked: {}", taken.account);
                            }
                            if let Some(more) = more {
                                println!("{more}");
                            }
                            let (dropped, more) = vaultd::listed(
                                &status.dropped,
                                "key roots dropped at the last unlock,",
                            );
                            for account in dropped {
                                println!("key roots dropped at the last unlock (they did not open): {account}");
                            }
                            if let Some(more) = more {
                                println!("{more}");
                            }
                            if let Some(note) = vaultd::peer_check_note(cfg!(target_os = "linux")) {
                                println!("{note}");
                            }
                        }
                        vaultd::Found::Nothing => println!(
                            "no vault process runs (one starts locked when a key is needed)"
                        ),
                        // (An answer to a question, as the line above is: on standard output, status 0.)
                        vaultd::Found::LockHeld => {
                            println!("{}", vaultd::lock_held_said(vaultd::HeldAt::Status))
                        }
                        // (The same: what this command found, on standard output, status 0.)
                        vaultd::Found::LockNotKnown(error) => {
                            println!("{}", vaultd::lock_not_known_said(&error))
                        }
                    }
                    Ok(())
                }
                VaultCommand::Unlock { password_stdin } => {
                    let vault = VaultClient::new(&home);
                    if !password_stdin {
                        if !vault.status()?.locked {
                            println!("the vault is unlocked");
                            return Ok(());
                        }
                        return unlock_vault_here(&vault);
                    }
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line)?;
                    let password = line.trim_end_matches(['\n', '\r']);
                    let status = match vault.status()?.password_set {
                        // (The first password of a home is the one first given: here too.)
                        false => vault
                            .set_password("", password)
                            .and_then(|_| vault.status())?,
                        true => vault.unlock_vault(password)?,
                    };
                    say_taken(&status);
                    eprintln!("{}", lock::WHILE_UNLOCKED);
                    Ok(())
                }
                VaultCommand::Lock => {
                    let vault = VaultClient::new(&home);
                    match vault.found() {
                        vaultd::Found::Answers => vault.lock_now()?,
                        // (Nothing answers at the home's socket, and the home's lock was given to
                        // the look or has no file. That much is known, and no more:
                        // `vaultd::Found::Nothing`.)
                        vaultd::Found::Nothing => {}
                        // What holds the home's lock was not reached, so nothing is said to be locked:
                        // this command's failure, with status 1.
                        vaultd::Found::LockHeld => {
                            bail!("{}", vaultd::lock_held_said(vaultd::HeldAt::Lock))
                        }
                        // Whether anything holds the home's lock is not known, so nothing is said
                        // to be locked either: this command's failure, with status 1.
                        vaultd::Found::LockNotKnown(error) => {
                            bail!("{}", vaultd::lock_not_known_said(&error))
                        }
                    }
                    println!("the vault is locked");
                    Ok(())
                }
                VaultCommand::Password => {
                    let vault = VaultClient::new(&home);
                    unlock_vault_here(&vault)?;
                    let old = rpassword::prompt_password("The vault's password now: ")?;
                    vault.set_password(&old, &new_vault_password()?)?;
                    println!("the vault's password is the new one");
                    Ok(())
                }
                VaultCommand::Idle { seconds } => {
                    let vault = VaultClient::new(&home);
                    unlock_vault_here(&vault)?;
                    vault.set_idle(seconds)?;
                    println!("the vault locks after {seconds} s with nothing asked");
                    Ok(())
                }
                VaultCommand::Reset => {
                    VaultClient::new(&home).reset()?;
                    println!("the vault's password is dropped, and what it held in memory with it: the keys' files stay, and each account signs in through the browser again for its sealed data");
                    Ok(())
                }
            }
        }
        Command::Apps => {
            let mut context = context(&cli.node)?;
            let mut driver = driver(&mut context).await?;
            println!("{:<14} {:<14} {}", "APP", "CLIENT PLUGIN", "TERMINAL VIEW");
            for app in driver.apps.candidates() {
                // (A file that ends in the sign-in ends the list: what was
                // printed stays, and the command ends with its sentence.)
                let plugin = driver.has(&app, apps::PLUGIN_FILE)?;
                let view = driver.has(&app, apps::VIEW_FILE)?;
                if plugin || view {
                    println!(
                        "{app:<14} {:<14} {}",
                        if plugin { "yes" } else { "-" },
                        if view {
                            "yes: psicl ".to_string() + &app
                        } else {
                            "-".to_string()
                        }
                    );
                }
            }
            Ok(())
        }
        Command::Checkers { account } => {
            for line in checkers_said(&cli.node, account.as_deref()).await? {
                println!("{line}");
            }
            Ok(())
        }
        Command::Open(args) => open(&cli.node, args).await,
        Command::App(words) => {
            let Some(app) = words.first() else {
                bail!("which app?")
            };
            // `psicl <app> <command> …`: one of the app's own commands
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
                return command_ended(context.floor_file.as_deref(), &mut driver, result);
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

/// `psicl checkers [<account>]`: the lines it prints
/// ([`checkers::said_of_list`]) of the list the node named with `-a` gives
/// now. The list is read with the one request a signing and a client
/// plugin's `key_checkers` are answered from
/// ([`node::Node::checkers_asked`]: as nobody, bytes asked for, kept
/// nowhere); where there is no list, it is said in the three sentences a
/// plugin is told.
///
/// NOTHING OF THIS TERMINAL'S IS TOUCHED: no home is located, read or
/// written, no vault and no broker is asked, nobody is signed in and no
/// token is sent. That is why the node is named every time: the network
/// psicl remembers is kept in the home.
async fn checkers_said(options: &NodeOptions, account: Option<&str>) -> Result<Vec<String>> {
    // (What was typed is looked at before the node is asked anything.)
    let account = match account {
        Some(typed) => Some((typed, checkers::account_asked(typed)?)),
        None => None,
    };
    let Some(api) = options.api.as_deref() else {
        bail!("which node? `psicl checkers -a https://<node>`: this command reads nothing this terminal remembers, so the node is named every time");
    };
    let node = node::Node::new(
        api,
        options.proxy.as_deref(),
        options.ca.as_deref(),
        options.local,
    )?;
    let list = node
        .checkers_asked()
        .await
        .map_err(|none| anyhow!("{}", none.to_a_plugin()))?;
    checkers::said_of_list(&list, account)
}

/// `psicl background [list | on <app> | off <app>]` on one account's
/// switches on one network: what it prints. The setting is named as it is
/// everywhere a person reads it ([`background::NAME`]).
///   - with nothing, or `list`: the name, then each app that ASKED, whether
///     it is on for it, and under it the app's own words for why, as text
///     and as the app's;
///   - `on`, `off`: the switch of an app that asked, and of no other (an app
///     asks with its reason, from its own open view; the person is asked
///     there the first time). The reason it gave stays as it gave it. `on`
///     says what the question says of it: that it may use the person's
///     fuel, and that they are told each time the app acts.
fn background_command(
    switches: &background::Switches,
    command: Option<BackgroundCommand>,
    now_ms: u64,
) -> Result<Vec<String>> {
    let (app, on) = match command {
        None | Some(BackgroundCommand::List) => {
            let rows = switches.list();
            if rows.is_empty() {
                return Ok(vec![format!("{}: no app has asked", background::NAME)]);
            }
            return Ok(std::iter::once(format!("{}:", background::NAME))
                .chain(rows.iter().flat_map(|row| {
                    [
                        format!("  {}: {}", row.app, if row.on { "on" } else { "off" }),
                        format!("      {} says: {}", row.app, row.reason),
                    ]
                }))
                .collect());
        }
        Some(BackgroundCommand::On { app }) => (app, true),
        Some(BackgroundCommand::Off { app }) => (app, false),
    };
    if switches.get(&app).is_none() {
        bail!(
            "{app} has not asked for background transactions: open it, and it asks when it needs to"
        );
    }
    switches.set(&app, on, None, now_ms)?;
    Ok(vec![if on {
        format!(
            "{}: on for {app}. {} {}",
            background::NAME,
            background::MAY_USE_FUEL,
            background::TOLD_EACH_TIME
        )
    } else {
        format!("{}: off for {app}.", background::NAME)
    }])
}

/// Signs in: the node gives a token for a signed `loginSys`; remembered.
/// Returns the network's id.
async fn sign_in(context: &mut Context_, account: &str, key: &str) -> Result<String> {
    let session = sign_in_to(context, account, key).await?;
    session.save(&context.home)?;
    Ok(session.chain.unwrap_or_default())
}

/// The account a sign-in is for, from what was typed: an account's NAME,
/// and nothing else. A number's text (`#...`) names the same account to
/// the node, which signs it in; but what was typed is what this terminal
/// keeps as the user (the session's, the broker's, the folder of what the
/// user allowed), so that account would be two users here: the name's and
/// the number's. A number's text is told what it is and what to type
/// instead; any other text is only refused.
fn signs_in_as(account: &str) -> Result<psibase::AccountNumber> {
    account
        .parse::<psibase::AccountName>()
        .map(|name| name.number())
        .map_err(|_| {
            let a_number =
                account.starts_with('#') && psibase::AccountNumber::from_exact(account).is_ok();
            match a_number {
                true => anyhow!("not an account name: {account} ({A_NUMBERS_TEXT})"),
                false => anyhow!("not an account name: {account}"),
            }
        })
}

/// What a sign-in says of a text that is an account's number.
const A_NUMBERS_TEXT: &str = "that is an account's number: sign in with its name";

/// The sign-in itself: the context's session is the signed-in one
/// afterwards, and is returned; it is saved nowhere.
async fn sign_in_to(context: &mut Context_, account: &str, key: &str) -> Result<Session> {
    // Before the vault or the node is asked anything.
    let user = signs_in_as(account)?;
    let vault = VaultClient::new(&context.home);
    vault
        .public_key(key)
        .with_context(|| format!("`psicl key import <file> {}` first", option("name", key)))?;
    // The vault process keeps a key unlocked for the psicl that come
    // after: the passphrase is asked for when it is locked.
    if !vault.is_unlocked(key) {
        unlock(
            &vault,
            &context.home,
            key,
            &format!("The passphrase of the key `{key}`: "),
        )?;
    }
    // (A person's sign-in is another session: a holder of its own, made
    // as nobody. What still holds the holder of the session before is
    // not touched by it.)
    context.args.token = node::Held::default();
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
        .login(user, |transaction, sign_for, stored| {
            let signing = vault.prepare(key, transaction, sign_for, stored)?;
            let call = broker
                .sign_in(signing.signed_hash.to_vec())
                .map_err(|why| anyhow!("{why}"))?;
            Ok(VaultClient::assemble(
                signing.packed,
                vault.sign_digest(key, &call.digest)?,
            ))
        })
        .await
        .map_err(|error| match format!("{error:#}").contains(crate::node::KEY_REFUSED) {
            // The node does not take this key for the account: not its
            // key, or no longer (replaced from the browser).
            true => anyhow!(
                "the network does not take the key `{key}` for {account}: the key was replaced; sign in again (run `psicl` and choose Sign in). \
                 If that key never was {account}'s, it is not this account's key."
            ),
            false => error,
        })?;
    // (A person's sign-in: it takes the next number of the home's
    // sign-ins, which is what tells it from a token the host got again by
    // itself.)
    context
        .session
        .signed_in(&context.home, &chain, account, &token, key);
    context.args.token = node::Held::of(Some(token));
    Ok(context.session.clone())
}

/// `psicl login <account> --network <address>`: signs in on another
/// network than the home's own, and keeps that session beside it
/// ([`networks`]). The home's own session is not touched. The node there
/// is `https://<address>`, reached as the home's own is (its certificate
/// authority, unless `--ca` names one). What was done, in a line.
async fn sign_in_beside(
    options: &NodeOptions,
    home: &Home,
    own: &Session,
    account: &str,
    key: &str,
    network: &str,
) -> Result<String> {
    // Before this home's vault is asked for the key (and so before the
    // advice to import one under the name that was typed).
    signs_in_as(account)?;
    if let Some(why) = networks::fault(network) {
        bail!("`{network}`: {why}");
    }
    let session = Session {
        api: Some(networks::api_of(network)),
        proxy: None,
        ca: options.ca.clone().or_else(|| own.ca.clone()),
        ..Session::default()
    };
    let args = apps::NodeArgs {
        api: networks::api_of(network),
        proxy: None,
        ca: session.ca.clone(),
        local: options.local,
        token: node::Held::default(),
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
/// psicl keeps: its own store. Nothing where a passphrase was given
/// beforehand (`$PSICL_PASSPHRASE` wins: nothing is made, read or kept).
fn own_kept(home: &Home) -> keep::Kept {
    match std::env::var_os("PSICL_PASSPHRASE") {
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
/// comes to it must have the same of (see `brokerd`). The session is
/// named by WHICH SIGN-IN it is (the network, the account, the key and
/// the number of the person's sign-in: [`config::WhichSignIn`]) and by
/// nothing of its token: a token the host got again by itself (a quiet
/// renewal) is the same sign-in, and its terminals go on being taken.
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
    put("--ca", context.args.ca.clone().unwrap_or_default());
    put("--local", options.local.to_string());
    put(
        "signed-in user",
        context.session.user.clone().unwrap_or_default(),
    );
    put(
        "signed-in key",
        context.session.key.clone().unwrap_or_default(),
    );
    put("sign-in", context.session.which_sign_in().to_string());
    for (service, dir) in &context.dev {
        put(&format!("--dev {service}"), dir.display().to_string());
    }
    // What the process reads of its environment. Not the home (it is where
    // the socket is), not the passphrase (a terminal's, given with its
    // hello), not what is said per terminal.
    for (name, value) in std::env::vars() {
        if name.starts_with("PSICL_")
            && !["PSICL_HOME", "PSICL_PASSPHRASE", "PSICL_NO_BROWSER"].contains(&name.as_str())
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
    if let Some(ca) = &context.args.ca {
        command.args(["--ca", ca]);
    }
    if options.local {
        command.arg("--local");
    }
    for entry in &options.dev {
        command.args(["--dev", entry]);
    }
    command
        .args(["broker", "serve"])
        .env("PSICL_HOME", &context.home.0)
        .env_remove("PSICL_PASSPHRASE")
        .env_remove("PSICL_NO_BROWSER")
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
        // A person at this terminal with an account signed in: the vault's password is asked for HERE, before
        // the screen is taken over (a broker process and a view never ask for it).
        if !args.headless && context.session.key.is_some() {
            if let Err(error) = unlock_vault_here(&VaultClient::new(&context.home)) {
                eprintln!("psicl: {error:#}");
            }
        }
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
        // (`$PSICL_PRIVATE`: `--private` for every psicl of a script or a test run.)
        let private = args.private || std::env::var_os("PSICL_PRIVATE").is_some();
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
            let given = std::env::var("PSICL_PASSPHRASE").ok();
            let keep = given.is_none().then(|| keep::Keep::locate(&context.home));
            let hello = brokerd::Hello {
                version: brokerd::VERSION,
                cols: size.0,
                rows: size.1,
                app: first.clone(),
                yes: args.yes,
                // (This terminal's own word; `$PSICL_NO_BROWSER` of its
                // process says the same as `--no-browser`.)
                headless: args.headless
                    || options.no_browser
                    || std::env::var_os("PSICL_NO_BROWSER").is_some(),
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
                    // The new passphrase this terminal lent is kept HERE,
                    // for the key the broker process names, when a locked
                    // vault took that key in under it (`keep`): no session
                    // ends for such a key, so nothing else would keep it.
                    if let Some(lent) = lent.clone() {
                        let store = keep::Keep::locate(&context.home);
                        remote.keeps(Box::new(move |name| store.keep(name, &lent).map(|_| ())));
                    }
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
                let (available, ended, trial) = match &args.app {
                    Some(_) => (Vec::new(), None, KeyTrial::Due),
                    None => {
                        let candidates = driver.apps.candidates();
                        driver.with_a_view(candidates)
                    }
                };
                let mut seat =
                    tui::Seat::local(driver, first.as_deref(), available, trial, &network, size)?;
                if let tui::Seat::Local(app, _) = &mut seat {
                    app.list_ended(ended);
                    if args.headless {
                        // Nobody is at this screen: no browser is opened for
                        // a sign-in. The terminal's own, as in a broker
                        // process.
                        app.headless = Some(true);
                    }
                }
                seat
            }
        };
        let outcome = if args.headless {
            tui::headless(seat, &args.keys).await?
        } else {
            tui::interactive(seat).await?
        };
        // (What this terminal was told to keep during the session and
        // could not: said now that the screen is the shell's again.)
        for (name, why) in crate::signin::take_unkept() {
            eprintln!("psicl: the passphrase of {name}'s key could not be kept ({why}): when the vault has locked the key, sign in with your browser again");
        }
        match outcome {
            tui::Outcome::Quit => return Ok(()),
            tui::Outcome::Lost(why) => {
                // The broker process is gone (the user said to go on: Enter
                // on its notice) or did not take this terminal: said, and
                // an attended terminal starts over, which starts another.
                eprintln!("psicl: {why}");
                if args.headless {
                    bail!("{why}");
                }
            }
            tui::Outcome::Follow(why) => {
                // The home has one session, and another terminal changed
                // it: this terminal goes on as what the home now says
                // (signed out: the signed-out landing page).
                eprintln!("psicl: {why}");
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
                        Some(Err(error)) => eprintln!("psicl: the passphrase of {account}'s key could not be kept ({error:#}): when the vault has locked the key, sign in with your browser again"),
                        None => {}
                    }
                }
                // The terminal is the user's again here: the passphrase is
                // asked on it, as `psicl login` asks.
                sign_in(&mut context, &account, &account).await?;
                eprintln!("signed in as {account}");
                if crate::signin::take_in_file() {
                    eprintln!("psicl: {}", keep::FILE_NOTICE);
                }
                then = crate::signin::take_then();
            }
            tui::Outcome::Switch(None) => {
                forget_key_of(&context.home, context.session.key.as_deref());
                context.session.user = None;
                context.session.token = None;
                context.session.key = None;
                context.session.save(&context.home)?;
                context.args.token = node::Held::default();
                eprintln!("signed out");
            }
        }
        if args.headless {
            // A script's keys were for the session that ended.
            return Ok(());
        }
    }
}

/// The one-time key of `psicl sign-in --test-key` as its file writes it: a
/// P-256 private key in PKCS #8 PEM, and in no other form.
fn test_key_of(text: &str) -> Result<p256::SecretKey> {
    use p256::pkcs8::DecodePrivateKey;
    p256::SecretKey::from_pkcs8_pem(text.trim())
        .map_err(|_| anyhow!("the test key is a P-256 private key in a PKCS #8 PEM file"))
}

/// `psicl sign-in --test-key`: the terminal's half of the browser sign-in
/// as the sign-in page's own tests need it. Two JSON lines: the link and
/// code; then the record that arrived (its private key as its public key),
/// or why it was refused.
fn test_sign_in(
    key: &std::path::Path,
    port: u16,
    nonce: Option<String>,
    account: &str,
    machine: Option<String>,
    chain: &str,
    root: &str,
) -> Result<()> {
    if std::env::var("PSICL_TEST_SIGN_IN").as_deref() != Ok("1") {
        bail!("`psicl sign-in --test-key` is for tests of the sign-in page: it signs nothing in. Set PSICL_TEST_SIGN_IN=1 to run it.");
    }
    let text =
        std::fs::read_to_string(key).with_context(|| format!("reading {}", key.display()))?;
    let secret = test_key_of(&text)?;
    let nonce = match nonce {
        Some(nonce) => handoff::unb64(&nonce)?,
        None => handoff::random(16)?,
    };
    let machine = machine.map_or_else(handoff::machine, |name| {
        handoff::machine_name(name.as_bytes())
    });
    let offer = handoff::Offer {
        secret,
        nonce,
        port,
        machine,
        account: account.to_string(),
    };
    let (hand, deliveries) = std::sync::mpsc::channel();
    let hand = move |delivery| hand.send(delivery).is_ok();
    let listener = handoff::Listener::start(port, &offer.nonce, hand)?;
    println!(
        "{}",
        serde_json::json!({ "link": offer.link(root), "code": offer.code(), "port": listener.port, "nonce": handoff::b64(&offer.nonce) })
    );
    let wait = std::env::var("PSICL_SIGNIN_TIMEOUT_S")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300);
    let Ok(delivery) = deliveries.recv_timeout(std::time::Duration::from_secs(wait)) else {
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
        handoff::check(&record, chain, now, account)?;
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
                let text = record.roots_for_the_vault()?;
                let taken = vault.handle(&psibase_vault::Request {
                    method: psibase_vault::method::ROOTS_HOLD.to_string(),
                    name: "test".to_string(),
                    text: text.as_str().to_string(),
                    ..Default::default()
                });
                let roots = match taken.error {
                    Some(error) => {
                        bail!("the record's key roots are not ones the vault takes: {error}")
                    }
                    None => taken
                        .bytes
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>(),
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
    // The tab is answered before the listener goes: its thread says when
    // the tab's page is written, and that is waited for (with a limit, for
    // a thread that never says so), not a time in which it probably was.
    handoff::answered_within(&delivery.answered, handoff::ANSWERED_WAIT);
    Ok(())
}

/// WHAT A COMMAND'S RUN SAYS OF THE TRANSACTIONS THAT WERE SENT WHILE IT
/// RAN (`known`), a line each, as they go to the error stream behind
/// `psicl: `:
///   - one of the command's own was applied: the block the newest of
///     them is in, which the node's reply named. WHERE THE COMMAND SENT
///     SEVERAL: how many of how many were applied, after that block;
///   - one an app's plugin sent OF ITS OWN ACCORD was applied: the same,
///     and that it was that app's (a line for each such app; where
///     several of that app's were, how many). It is not called the
///     command's;
///   - the command FAILED and the outcome of one is not known: that it
///     is not (of how many, where several), and to look before sending
///     again. NOT after an end at the hold ([`Run::AtTheHold`]): there
///     the failure's own words say it, and it is said once.
fn said_of_the_sent(known: &driver::Known, how: Run) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(block) = known.its_own() {
        let line = applied_line(block);
        lines.push(match (known.applied_of_its_own(), known.sent) {
            (_, 0 | 1) => line,
            (applied, sent) => {
                let said = driver::SOME_OF_THOSE_IT_SENT
                    .replace("{applied}", &driver::was_or_were(applied))
                    .replace("{sent}", &sent.to_string());
                format!("{line}: {said}")
            }
        });
    }
    for (app, block) in known.of_their_own_accord() {
        let whose = match known.applied_of(app) {
            0 | 1 => driver::SENT_OF_ITS_OWN_ACCORD.to_string(),
            several => {
                driver::SEVERAL_SENT_OF_ITS_OWN_ACCORD.replace("{applied}", &several.to_string())
            }
        };
        let whose = whose.replace("{app}", app);
        lines.push(format!("{}: {whose}", applied_line(block)));
    }
    match (how, known.not_known) {
        (Run::Answered | Run::AtTheHold, _) | (Run::Failed, 0) => {}
        (Run::Failed, 1) => lines.push(driver::A_RUNS_OUTCOME_NOT_KNOWN.to_string()),
        (Run::Failed, many) => {
            lines.push(driver::A_RUNS_OUTCOMES_NOT_KNOWN.replace("{many}", &many.to_string()))
        }
    }
    lines
}

/// That a transaction was applied, and the block it is in.
fn applied_line(block: u32) -> String {
    format!("applied in block {block}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_authority_is_given_as_ca_and_under_no_other_name() {
        let cli = Cli::try_parse_from(["psicl", "--ca", "/some/authority", "whoami"])
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cli.node.ca.as_deref(), Some("/some/authority"));
        // After the command too, as every option of the node's.
        let cli = Cli::try_parse_from(["psicl", "whoami", "--ca", "/some/authority"])
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cli.node.ca.as_deref(), Some("/some/authority"));
        // The spelling that was: no option of this tool.
        assert!(
            Cli::try_parse_from(["psicl", "--cacert", "/some/ca.pem", "whoami"]).is_err(),
            "--cacert is still taken"
        );
    }

    /// WHAT A RUN SAYS OF ITS TRANSACTIONS, a line each. Of one of the
    /// command's own that was applied: its block, the newest. Of one an
    /// app's plugin sent of its own accord: its block, and that it was
    /// that app's; said for each app once, with that app's newest block.
    /// That an outcome is not known: of a failed run only, and NOT of one
    /// that ended at the hold, whose own words say it. HOW MANY WENT IS
    /// SAID WHERE IT WAS MORE THAN ONE: of the command's own, how many of
    /// those it sent were applied; of an app's own accord and of unknown
    /// outcomes, how many.
    /// THE FAULTS: the newest block of all said as the command's own; an
    /// app's own send said in the command's line; the not-known line said
    /// of a run that was answered, left out of one that failed, or said
    /// again after an end at the hold; and several said as one (the
    /// command's own, an app's, the unknown outcomes).
    #[test]
    fn a_run_says_of_each_applied_transaction_whose_it_was_and_of_an_unknown_outcome_when_it_failed(
    ) {
        use driver::{Known, Whose};
        let shops = || Whose::OwnAccord("shop".to_string());
        let own = Known {
            applied: vec![(58, Whose::TheCommands)],
            not_known: 1,
            sent: 1,
        };
        let mixed = Known {
            applied: vec![
                (58, Whose::TheCommands),
                (60, shops()),
                (61, Whose::OwnAccord("bank".to_string())),
                (63, shops()),
            ],
            not_known: 2,
            sent: 3,
        };
        let one = "applied in block 58";
        let of_three = "applied in block 58: of the 3 transactions this command sent, 1 was applied (the newest in this block)";
        let shops_line = "applied in block 63: the newest of 2 applied transactions shop sent of its own accord while this command ran";
        let banks_line =
            "applied in block 61: a transaction bank sent of its own accord while this command ran";
        let not_known = "the outcome of a transaction sent while this command ran is not known: look before sending it again";
        let two_not_known = "the outcomes of 2 transactions sent while this command ran are not known: look before sending them again";
        let lines = |said: &[&str]| -> Vec<String> { said.iter().map(|s| s.to_string()).collect() };
        assert_eq!(
            (
                said_of_the_sent(&own, Run::Failed),
                said_of_the_sent(&own, Run::AtTheHold),
                said_of_the_sent(&mixed, Run::Answered),
                said_of_the_sent(&mixed, Run::Failed),
                said_of_the_sent(&Known::default(), Run::Failed)
            ),
            (
                lines(&[one, not_known]),
                lines(&[one]),
                lines(&[of_three, shops_line, banks_line]),
                lines(&[of_three, shops_line, banks_line, two_not_known]),
                Vec::new()
            )
        );
    }

    /// HOW A SEND ENDS, as `main` ends it: the words it fails with (none
    /// where it said why as it went, or came to its end), what its run
    /// says on the error stream, and the status of the process.
    fn a_send_ends(known: &driver::Known, came: Result<bool>) -> (String, Vec<String>, i32) {
        let ended = across::Ended {
            came,
            known: known.clone(),
        };
        match send_ended(ended) {
            (said, Ok(status)) => (String::new(), said, status),
            (said, Err(error)) => (format!("{error:#}"), said, status_of(&error)),
        }
    }

    /// The send itself refused, as `across::send` fails with it.
    fn refused(known: &driver::Known, refusal: &str) -> Result<bool> {
        Err(anyhow::Error::new(across::Refused::of(known, refusal)))
    }

    /// What is known where the send's one transaction was applied, and
    /// besides it how many outcomes are not known.
    fn applied_in_61(not_known: usize) -> driver::Known {
        driver::Known {
            applied: vec![(61, driver::Whose::TheCommands)],
            not_known,
            sent: 1,
        }
    }

    /// What the end at the hold says to a run of one command that the
    /// bridge's plugin was asked by, before what is known of the
    /// transactions.
    const AT_THE_BRIDGES_HOLD: &str = "updates of bridge are on hold since a subscription came to nothing, and this command has no answer. This run does not ask again; a new run asks again at once.";

    /// `psicl send` ENDS BY A COMMAND'S RULE. THE SEND ITSELF IS REFUSED
    /// AND NONE OF ITS TRANSACTIONS IS APPLIED OR OF AN OUTCOME THAT IS
    /// NOT KNOWN: the refusal's words after "Nothing was sent: ", no line
    /// of a transaction, the plain status. So where nothing was pushed,
    /// and so where one was pushed and the network refused it: that one is
    /// known not to be applied.
    /// THE FAULTS: the lead-in is never said; it is said by whether one
    /// was pushed; the refusal is said with its kind.
    #[test]
    fn a_send_refused_with_nothing_applied_says_that_nothing_was_sent_and_ends_1() {
        let nothing = driver::Known::default();
        let refused_by_the_network = driver::Known {
            sent: 1,
            ..driver::Known::default()
        };
        let said = "Nothing was sent: alice has 2 psi, not 10".to_string();
        let refusal = "chain: alice has 2 psi, not 10";
        assert_eq!(
            (
                a_send_ends(&nothing, refused(&nothing, refusal)),
                a_send_ends(
                    &refused_by_the_network,
                    refused(&refused_by_the_network, refusal)
                )
            ),
            ((said.clone(), Vec::new(), 1), (said, Vec::new(), 1))
        );
    }

    /// REFUSED AFTER ITS TRANSACTION WAS PUSHED, AND NO WORD CAME OF WHAT
    /// BECAME OF IT: the refusal's words alone (that nothing was sent is
    /// not known), the run's line that the outcome is not known, and the
    /// status of an unknown outcome.
    /// THE FAULTS: the lead-in is said whatever is known; the plain
    /// status; the run's lines are left out.
    #[test]
    fn a_send_refused_with_an_outcome_that_is_not_known_does_not_say_that_nothing_was_sent() {
        let pushed = driver::Known {
            applied: Vec::new(),
            not_known: 1,
            sent: 1,
        };
        assert_eq!(
            a_send_ends(
                &pushed,
                refused(&pushed, "unknown-outcome: the connection ended")
            ),
            (
                "the connection ended".to_string(),
                vec![driver::A_RUNS_OUTCOME_NOT_KNOWN.to_string()],
                4
            )
        );
    }

    /// What a send says that ended at the hold after something was sent.
    const NOT_FINISHED: &str =
        "No answer came on this network, so the send was not finished from here.";

    /// What the hold's words say after [`AT_THE_BRIDGES_HOLD`] where one
    /// the command sent was applied, and where an outcome is not known.
    const WAS_APPLIED: &str = " The transaction this command sent was applied.";
    const IS_NOT_KNOWN: &str = " The outcome of a transaction sent while this command ran is not known: look before sending it again.";

    /// ENDED AT THE HOLD AFTER ITS TRANSACTION WAS APPLIED: that no answer
    /// came, and no place where what was sent is shown, IN PLACE OF THE
    /// HOLD'S WORDS (they say that a new run asks again), and no "Nothing
    /// was sent"; the run's line names the block; the status of an applied
    /// one.
    /// THE FAULTS: the hold's words are said; a list is named that shows
    /// what was sent; the lead-in is said whatever is known; the plain
    /// status; the run's lines are left out.
    #[test]
    fn a_send_ended_at_the_hold_after_its_transaction_was_applied_says_that_no_answer_came_and_ends_3(
    ) {
        let applied = applied_in_61(0);
        let hold = format!("not-live: {AT_THE_BRIDGES_HOLD}{WAS_APPLIED}");
        assert_eq!(
            a_send_ends(&applied, refused(&applied, &hold)),
            (NOT_FINISHED.to_string(), vec![applied_line(61)], 3)
        );
    }

    /// AND WHERE THE OUTCOME OF ANOTHER IS NOT KNOWN, the run's lines say
    /// so, once: the hold's words, which said it, are not in the failure.
    /// THE FAULTS: the hold's words are said; the run's line of an unknown
    /// outcome is left out after an end at the hold.
    #[test]
    fn a_send_ended_at_the_hold_with_one_applied_and_an_unknown_outcome_says_each_once() {
        let known = applied_in_61(1);
        let hold = format!("not-live: {AT_THE_BRIDGES_HOLD}{WAS_APPLIED}{IS_NOT_KNOWN}");
        assert_eq!(
            a_send_ends(&known, refused(&known, &hold)),
            (
                NOT_FINISHED.to_string(),
                vec![
                    applied_line(61),
                    driver::A_RUNS_OUTCOME_NOT_KNOWN.to_string()
                ],
                3
            )
        );
    }

    /// ENDED AT THE HOLD WITH AN OUTCOME THAT IS NOT KNOWN AND NONE
    /// APPLIED: the run's line that the outcome is not known, the same
    /// sentence in place of the hold's words, and the status of an unknown
    /// outcome.
    /// THE FAULTS: the hold's words are said; the run's line is left out
    /// after an end at the hold; the lead-in is said whatever is known.
    #[test]
    fn a_send_ended_at_the_hold_with_an_unknown_outcome_alone_says_it_once_and_ends_4() {
        let pushed = driver::Known {
            applied: Vec::new(),
            not_known: 1,
            sent: 1,
        };
        let hold = format!("not-live: {AT_THE_BRIDGES_HOLD}{IS_NOT_KNOWN}");
        assert_eq!(
            a_send_ends(&pushed, refused(&pushed, &hold)),
            (
                NOT_FINISHED.to_string(),
                vec![driver::A_RUNS_OUTCOME_NOT_KNOWN.to_string()],
                4
            )
        );
    }

    /// ENDED AT THE HOLD WITH NOTHING SENT: the hold's words WHOLE, after
    /// "Nothing was sent: " (a new run is what a person does then), no
    /// line of a transaction, the plain status.
    /// THE FAULT: the sentence of a send that was not finished is said
    /// where nothing was sent.
    #[test]
    fn a_send_ended_at_the_hold_with_nothing_sent_says_the_holds_words_whole_and_ends_1() {
        let nothing = driver::Known::default();
        assert_eq!(
            a_send_ends(
                &nothing,
                refused(&nothing, &format!("not-live: {AT_THE_BRIDGES_HOLD}"))
            ),
            (
                format!("Nothing was sent: {AT_THE_BRIDGES_HOLD}"),
                Vec::new(),
                1
            )
        );
    }

    /// "SENT" WAS SAID AND IT WAS NOT DELIVERED on the other network: it
    /// said why as it went, the run's line names the block the send is
    /// in, and the status is an applied one's.
    /// THE FAULTS: the plain status; the run's lines are left out; one
    /// that said why as it went ends as one that came to its end.
    #[test]
    fn a_send_that_was_sent_and_not_delivered_ends_3_and_its_block_is_said() {
        assert_eq!(
            a_send_ends(&applied_in_61(0), Ok(false)),
            (String::new(), vec![applied_line(61)], 3)
        );
    }

    /// A NO with nothing sent (to "Send?", or to the wallet's question): no
    /// line, and the plain status, as before.
    /// THE FAULT: one that said why as it went ends as one that came to
    /// its end.
    #[test]
    fn a_send_the_person_said_no_to_ends_1_and_its_run_says_no_line() {
        assert_eq!(
            a_send_ends(&driver::Known::default(), Ok(false)),
            (String::new(), Vec::new(), 1)
        );
    }

    /// IT CAME TO ITS END: status 0 and none of the lines, whatever was
    /// sent.
    /// THE FAULT: one that came to its end is ended as one that did not.
    #[test]
    fn a_send_that_came_to_its_end_ends_0_and_its_run_says_none_of_the_lines() {
        assert_eq!(
            a_send_ends(&applied_in_61(0), Ok(true)),
            (String::new(), Vec::new(), 0)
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
                "psicl",
                "sign-in",
                "--account",
                "alice",
                "--test-key",
                "k.pem",
                "--port",
                "4000",
                "--nonce",
                NONCE,
            ]
            .as_slice(),
            [
                "psicl",
                "sign-in",
                "--account",
                "alice",
                "--test-key",
                "k.pem",
                "--port",
                "4000",
                &option("nonce", NONCE),
            ]
            .as_slice(),
            // (An option after it is still an option.)
            [
                "psicl",
                "sign-in",
                "--account",
                "alice",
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
                "psicl",
                "sign-in",
                "--account",
                "alice",
                "--test-key",
                "k.pem",
                "--port",
                "4000",
                "--chain",
                "-c0ffee",
            ]
            .as_slice(),
            [
                "psicl",
                "sign-in",
                "--account",
                "alice",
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
            ["psicl", "login", "alice", "--key", "-k_1"].as_slice(),
            ["psicl", "login", "alice", "--key=-k_1"].as_slice(),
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
            ["psicl", "key", "import", "a.pem", "--name", "-k_1"].as_slice(),
            ["psicl", "key", "import", "a.pem", "--name=-k_1"].as_slice(),
            ["psicl", "key", "import", "--name", "-k_1", "a.pem"].as_slice(),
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
            ["psicl", "open", "tokens", "--headless", "--keys", "- dump"].as_slice(),
            ["psicl", "open", "tokens", "--headless", "--keys=- dump"].as_slice(),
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
            "psicl",
            "sign-in",
            "--account",
            "alice",
            "--test-key",
            "k.pem",
            "--port",
            "4000",
            "-N"
        ])
        .is_err());
    }

    /// The one-time key of the sign-in's test command is read from a PEM
    /// file, the form a P-256 key is written in, and from nothing else.
    #[test]
    fn the_sign_in_test_key_is_a_pem_file_and_no_hex() {
        use p256::pkcs8::EncodePrivateKey;
        let key = p256::SecretKey::from_slice(&[0x11; 32]).unwrap();
        let pem = key.to_pkcs8_pem(p256::pkcs8::LineEnding::LF).unwrap();
        assert_eq!(
            test_key_of(pem.as_str()).unwrap().to_bytes(),
            key.to_bytes()
        );
        // The same 32 bytes as 64 hex digits: no key is written so.
        assert_eq!(
            test_key_of(&"11".repeat(32)).unwrap_err().to_string(),
            "the test key is a P-256 private key in a PKCS #8 PEM file"
        );
    }

    /// A command psicl shows a person carries such a value as ONE word.
    #[test]
    fn a_command_psicl_shows_carries_an_option_and_its_value_as_one_word() {
        assert_eq!(option("name", "-k_1"), "--name=-k_1");
        assert_eq!(
            option("nonce", "-NcEW7lKfxP_P3ckI_3E0A"),
            "--nonce=-NcEW7lKfxP_P3ckI_3E0A"
        );
        // And that word is read back as the option's value.
        let shown = [
            "psicl".to_string(),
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

    #[test]
    fn psicl_background_shows_the_apps_that_asked_and_switches_only_those() {
        // (A home of this test's own, removed when the test ends, however it ends.)
        struct OwnDir(PathBuf);
        impl Drop for OwnDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir =
            std::env::temp_dir().join(format!("psicl-background-command-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _own = OwnDir(dir.clone());
        let switches = background::Switches::of(&Home(dir), "c0ffee", "alice7");
        // What the words typed after `psicl` print, or are refused with, at the time `now_ms`.
        let typed = |words: &[&str], now_ms: u64| {
            let all: Vec<&str> = ["psicl"].iter().chain(words).copied().collect();
            let Some(Command::Background { command }) = Cli::try_parse_from(all)
                .map_err(|error| error.to_string())?
                .command
            else {
                panic!("not `psicl background`");
            };
            background_command(&switches, command, now_ms).map_err(|error| error.to_string())
        };
        // (The setting is named as it is everywhere a person reads it.)
        let none = vec!["Background transactions: no app has asked".to_string()];
        assert_eq!(typed(&["background"], 1), Ok(none.clone()));
        assert_eq!(typed(&["background", "list"], 1), Ok(none));
        // An app that never asked is not switched by the command, on or off.
        for word in ["on", "off"] {
            assert_eq!(
                typed(&["background", word, "exchange1"], 5),
                Err("exchange1 has not asked for background transactions: open it, and it asks when it needs to".to_string())
            );
        }
        // It asked, and the person said "Not now" (the question's answer is kept so): the command turns
        // it on, and off again. Its reason is shown as the app gave it, as the app's, under whether it is on.
        // Switched on, the command says what the question says of it: the fuel, and that each one is told.
        switches
            .set(
                "exchange1",
                false,
                Some("Cancel your orders <b>when</b> they expire"),
                1,
            )
            .unwrap();
        switches
            .set("chat2", true, Some("Send what you wrote"), 1)
            .unwrap();
        assert_eq!(
            typed(&["background", "on", "exchange1"], 5),
            Ok(vec![
                "Background transactions: on for exchange1. These may use your fuel. You will be notified each time it acts.".to_string()
            ])
        );
        assert_eq!(
            typed(&["background"], 6),
            Ok(vec![
                "Background transactions:".to_string(),
                "  chat2: on".to_string(),
                "      chat2 says: Send what you wrote".to_string(),
                "  exchange1: on".to_string(),
                "      exchange1 says: Cancel your orders <b>when</b> they expire".to_string(),
            ])
        );
        assert_eq!(
            switches.get("exchange1").map(|row| (row.on, row.at)),
            Some((true, 5))
        );
        assert_eq!(
            typed(&["background", "off", "exchange1"], 7),
            Ok(vec![
                "Background transactions: off for exchange1.".to_string()
            ])
        );
        assert_eq!(
            typed(&["background", "list"], 8).unwrap()[3..],
            [
                "  exchange1: off",
                "      exchange1 says: Cancel your orders <b>when</b> they expire",
            ]
        );
        assert_eq!(
            switches.get("chat2").map(|row| (row.on, row.at)),
            Some((true, 1)),
            "the other app's switch is as it was"
        );
    }

    /// A context on a home of the test's own with nothing in it: no vault
    /// process runs for it (a test's program starts none), and the node's
    /// address is one nothing listens on.
    fn a_new_home(name: &str) -> (Context_, crate::driver::tests::OwnHome) {
        let dir =
            std::env::temp_dir().join(format!("psicl-main-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let api = "https://localhost:1".to_string();
        let context = Context_ {
            home: Home(dir.clone()),
            session: Session {
                api: Some(api.clone()),
                ..Session::default()
            },
            args: apps::NodeArgs {
                api,
                proxy: None,
                ca: None,
                local: false,
                token: node::Held::default(),
            },
            dev: HashMap::new(),
            at_least: 0,
            floor_file: None,
        };
        (context, crate::driver::tests::OwnHome(dir))
    }

    /// A TERMINAL THAT COMES AFTER A QUIET RENEWAL IS TAKEN BY ITS USER'S
    /// BROKER PROCESS. The process was started with a list of settings,
    /// and a terminal that comes to it names its own: any that differs,
    /// and the terminal is refused or the process started again
    /// (`brokerd::differing`). The setting that stands for the sign-in
    /// says WHICH SIGN-IN it is (the network, the account, the key, the
    /// number of the person's sign-in) and nothing of the token. So a
    /// renewal, which gives the home another token, leaves the settings as
    /// they were; a person's new sign-in has the next number and they
    /// differ, by the setting `sign-in`. No setting holds the token. THE
    /// FAULT: the setting made of the token (a digest of it); or of
    /// nothing that tells one person's sign-in from the next.
    #[test]
    fn a_broker_processs_settings_say_which_sign_in_it_is_and_nothing_of_the_token() {
        let (mut context, _home) = a_new_home("settings-sign-in");
        let options = Cli::try_parse_from(["psicl", "whoami"])
            .unwrap_or_else(|e| panic!("{e}"))
            .node;
        let token = "eyJ0b2tlbiI6InRoZS1zZXNzaW9uLXRva2VuIn0.c2VjcmV0";
        context.session.chain = Some("c0ffee".to_string());
        context.session.user = Some("alice".to_string());
        context.session.key = Some("alice".to_string());
        context.session.token = Some(token.to_string());
        context.session.sign_in = Some(4);
        let started_with = settings(&options, &context);
        // A quiet renewal: another token, the sign-in it was.
        context.session.token = Some("the-renewed-token".to_string());
        let after_a_renewal = settings(&options, &context);
        // A person signs in again: the next number.
        context.session.sign_in = Some(5);
        let after_a_persons_sign_in = settings(&options, &context);
        let holds_the_token = started_with
            .iter()
            .any(|setting| setting.value.contains(token));
        assert_eq!(
            (
                brokerd::differing(&started_with, &after_a_renewal),
                brokerd::differing(&started_with, &after_a_persons_sign_in),
                holds_the_token
            ),
            (None, Some("sign-in".to_string()), false)
        );
    }

    /// What a person reads who signs in with tkbznonku's number's text.
    const NUMBER_REFUSED: &str =
        "not an account name: #lahl5g6q6hxia (that is an account's number: sign in with its name)";

    /// At both doors a number's text is told what it is and what to type;
    /// a text that is neither a name nor a number is only refused.
    #[tokio::test]
    async fn a_numbers_text_is_told_to_sign_in_with_the_name_and_no_other_text_is() {
        let (mut context, _home) = a_new_home("number-said");
        let options = Cli::try_parse_from(["psicl", "whoami"])
            .unwrap_or_else(|e| panic!("{e}"))
            .node;
        // (The last: a `#` text that is no account's number.)
        for (text, said) in [
            ("#lahl5g6q6hxia", NUMBER_REFUSED),
            ("No Such Name!", "not an account name: No Such Name!"),
            ("", "not an account name: "),
            ("#lahl5g6q6hxi", "not an account name: #lahl5g6q6hxi"),
        ] {
            let at_login = sign_in_to(&mut context, text, "k1").await.unwrap_err();
            assert_eq!(format!("{at_login:#}"), said, "login {text:?}");
            let beside = sign_in_beside(
                &options,
                &context.home,
                &context.session,
                text,
                "k1",
                "closed.localhost:1",
            )
            .await
            .unwrap_err();
            assert_eq!(format!("{beside:#}"), said, "login --network {text:?}");
        }
    }

    /// What a home holds, by name.
    fn held_by(home: &Home) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&home.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// On a new home, `psicl login tkbznonku --key k1 --api
    /// https://127.0.0.1:1` is refused (a node's address is a domain name),
    /// and the home has no network afterwards.
    #[test]
    fn a_new_homes_first_address_is_remembered_only_if_it_makes_a_node() {
        let (context, _home) = a_new_home("first-address");
        let home = context.home;
        let with = |api: &str| {
            Cli::try_parse_from(["psicl", "--api", api, "whoami"])
                .unwrap_or_else(|e| panic!("{e}"))
                .node
        };
        let refused = context_in(home.clone(), &with("https://127.0.0.1:1"))
            .err()
            .expect("an IP address is taken for a node's");
        assert_eq!(
            format!("{refused:#}"),
            "the node's address must be a domain name (apps are its subdomains): https://127.0.0.1:1/"
        );
        assert_eq!(
            Session::load(&home).api,
            None,
            "the refused address is the home's network"
        );
        assert_eq!(held_by(&home), [""; 0], "something was kept");
        // An address that makes a node is the home's network from its
        // first use on,
        let first = context_in(home.clone(), &with("https://localhost:1"))
            .unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(first.args.api, "https://localhost:1");
        assert_eq!(
            Session::load(&home).api.as_deref(),
            Some("https://localhost:1")
        );
        // and stays it: another is for that run only (a refused one too).
        let other = context_in(home.clone(), &with("https://other.localhost:1"))
            .unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(other.args.api, "https://other.localhost:1");
        let _ = context_in(home.clone(), &with("https://127.0.0.1:1"));
        assert_eq!(
            Session::load(&home).api.as_deref(),
            Some("https://localhost:1")
        );
    }

    /// `psicl login <account>` (and the sign-in screen's last step, which
    /// ends in the same function): tkbznonku is the account whose number's
    /// text is #lahl5g6q6hxia.
    #[tokio::test]
    async fn a_sign_in_is_for_an_accounts_name_and_a_numbers_text_is_refused_before_the_vault_is_asked(
    ) {
        let (mut context, _home) = a_new_home("login-name");
        for (text, said) in [
            ("#lahl5g6q6hxia", NUMBER_REFUSED),
            ("", "not an account name: "),
        ] {
            let refused = sign_in_to(&mut context, text, "k1").await.unwrap_err();
            assert_eq!(format!("{refused:#}"), said, "{text:?}");
        }
        // The account's name gets past that, to the vault (which a test's
        // program does not have): what was refused above is the text, and
        // it was refused before the key was asked for.
        let named = sign_in_to(&mut context, "tkbznonku", "k1")
            .await
            .unwrap_err();
        assert!(
            format!("{named:#}").starts_with("`psicl key import <file> --name=k1` first"),
            "{named:#}"
        );
        assert!(context.session.user.is_none(), "somebody is signed in");
        assert_eq!(held_by(&context.home), [""; 0], "something was kept");
    }

    /// `psicl login <account> --network <address>`.
    #[tokio::test]
    async fn a_sign_in_on_another_network_is_for_an_accounts_name_too() {
        let (context, _home) = a_new_home("beside-name");
        let options = Cli::try_parse_from(["psicl", "whoami"])
            .unwrap_or_else(|e| panic!("{e}"))
            .node;
        let network = "closed.localhost:1";
        let beside = |account: &'static str| {
            sign_in_beside(
                &options,
                &context.home,
                &context.session,
                account,
                "k1",
                network,
            )
        };
        let refused = beside("#lahl5g6q6hxia").await.unwrap_err();
        assert_eq!(format!("{refused:#}"), NUMBER_REFUSED);
        // The account's name gets past that, to this home's vault, which
        // holds no key: the advice that follows names a key that can be
        // imported.
        let named = beside("tkbznonku").await.unwrap_err();
        assert_eq!(
            format!("{named:#}"),
            networks::no_key_here("tkbznonku", "k1", network)
        );
        assert_eq!(held_by(&context.home), [""; 0], "something was kept");
    }
}

fn main() {
    // Before the options are read, the home is found or anything is made.
    earlier::end_the_run_if_set();
    let cli = Cli::parse();
    if cli.node.no_browser {
        std::env::set_var("PSICL_NO_BROWSER", "1");
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    if let Err(error) = runtime.block_on(run(cli)) {
        eprintln!("psicl: {error:#}");
        std::process::exit(status_of(&error));
    }
}
