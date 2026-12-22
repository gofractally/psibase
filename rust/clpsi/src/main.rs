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
mod background;
mod brokerd;

mod config;
mod driver;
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
mod signin;
mod told;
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
    /// A certificate authority to trust besides the system's: the
    /// directory that holds its `ca.pem`, or a PEM file. For a network
    /// whose certificate is signed by an authority of its own.
    #[arg(long, global = true, value_name = "DIR_OR_FILE", env = "PSIBASE_CA")]
    ca: Option<String>,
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
    /// Send tokens to somebody on another network: clpsi send 10 psi to bob@closed.localhost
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
    /// `clpsi <app>` opens the app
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
    unlock_vault_here(vault)?;
    if let Ok(passphrase) = std::env::var("CLPSI_PASSPHRASE") {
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
    for account in &status.dropped {
        eprintln!("clpsi: the key roots this vault held for the account {account} could not be opened and were dropped. Its signing key is kept. Sign in to it again through the browser (`clpsi login`) to have its sealed data readable here.");
    }
    for taken in &status.taken {
        let when = chrono::DateTime::from_timestamp(taken.when as i64, 0)
            .map(|at| {
                at.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        eprintln!("clpsi: while the vault was locked, keys were taken in for the account {} ({when}). If that was not you, `clpsi logout` it and replace that account's key.", taken.account);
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
        eprintln!("This terminal's vault has no password yet. It locks itself when you are away, and this password unlocks it. clpsi does not keep it anywhere.");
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
                eprintln!("clpsi: {error:#}");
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

/// How long a sign-out, or a sign-in that replaces a session, waits at
/// most for the node to take the old token back.
const RETIRE_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// What the developer's log calls a session whose token stayed good:
/// one that was signed out of, and one a new sign-in replaced.
const SIGNED_OUT: &str = "a signed-out session's";
const REPLACED: &str = "a replaced session's";

/// A SESSION THAT IS THE HOME'S NO LONGER HANDS ITS TOKEN BACK TO THE
/// NODE ([`node::Node::retire`]): one that was signed out of, or one a
/// new sign-in replaced (`whose`: [`SIGNED_OUT`], [`REPLACED`]). Left
/// alone, the token would stay good for its thirty days with nobody
/// holding it. `was`: the session as it was; the node asked is ITS node,
/// which for a replaced session may be another network's than the new
/// one's. WHAT IS TRUE NOW IS WRITTEN HERE BEFORE THIS IS CALLED: a
/// person who signs out is signed out, and a new sign-in stands,
/// whatever the node says; and the home's other terminals hear of the
/// change (its writer tells them) before the node closes their socket
/// for the token. The node is waited for `wait` at most. What is
/// returned is the line for the developer's log (`$CLPSI_LOG`) where the
/// token stayed good.
async fn retire_token_of(
    was: &Session,
    whose: &str,
    local: bool,
    wait: std::time::Duration,
) -> Option<String> {
    let token = was.token.as_deref()?;
    let node = apps::NodeArgs {
        api: was.api.clone()?,
        proxy: was.proxy.clone(),
        ca: was.ca.clone(),
        local,
        token: None,
    }
    .node();
    let why = match node {
        Err(error) => format!("{error:#}"),
        Ok(node) => match tokio::time::timeout(wait, node.retire(token)).await {
            Ok(Ok(())) => return None,
            Ok(Err(error)) => format!("{error:#}"),
            Err(_) => format!("the node did not answer in {wait:?}"),
        },
    };
    Some(format!("{whose} token could not be retired: {why}"))
}

/// The token of the session that `now` replaced is handed back
/// ([`retire_token_of`]). WHERE BOTH ARE ONE TOKEN, NOTHING IS RETIRED:
/// retiring it would end the sign-in that stands.
async fn retire_replaced(
    was: &Session,
    now: &Session,
    local: bool,
    wait: std::time::Duration,
) -> Option<String> {
    if was.token == now.token {
        return None;
    }
    retire_token_of(was, REPLACED, local, wait).await
}

/// A NEW SIGN-IN TAKES THE PLACE OF THE HOME'S SESSION (`clpsi login`
/// over a session, and a terminal's switch to another account). `session`
/// is written first, and then the token of the session it replaced is
/// handed back to that session's node ([`retire_replaced`], whose line
/// for the log is returned).
async fn replace_session(
    home: &Home,
    session: &Session,
    local: bool,
    wait: std::time::Duration,
) -> Result<Option<String>> {
    let was = Session::load(home);
    session.save(home)?;
    Ok(retire_replaced(&was, session, local, wait).await)
}

/// The same for the session beside the home's own for the network at
/// `address` (`clpsi login --network` over a session there): `session` is
/// kept there first, and then the token it replaced is handed back.
async fn replace_beside(
    home: &Home,
    address: &str,
    session: &Session,
    local: bool,
    wait: std::time::Duration,
) -> Result<Option<String>> {
    let was = networks::side(home, address);
    networks::save_side(home, address, session)?;
    match was {
        Some(was) => Ok(retire_replaced(&was, session, local, wait).await),
        None => Ok(None),
    }
}

/// NOBODY IS SIGNED IN ON THIS HOME ANY MORE (`clpsi logout`, and a
/// terminal's own sign-out): the key clpsi kept is forgotten, the home's
/// session is written without a user, and then its token is handed back
/// to the node ([`retire_token_of`], whose line for the log is
/// returned).
async fn sign_out(
    home: &Home,
    session: &mut Session,
    local: bool,
    wait: std::time::Duration,
) -> Result<Option<String>> {
    let was = session.clone();
    forget_key_of(home, session.key.as_deref());
    session.user = None;
    session.token = None;
    session.key = None;
    session.save(home)?;
    Ok(retire_token_of(&was, SIGNED_OUT, local, wait).await)
}

/// THE SESSION BESIDE THE HOME'S OWN FOR THE NETWORK AT `address` IS
/// SIGNED OUT OF (`clpsi logout --network`): it is forgotten, and then
/// its token is handed back to that network's node. What it was, and
/// the line for the log; `None`: nobody was signed in there.
async fn sign_out_beside(
    home: &Home,
    address: &str,
    local: bool,
    wait: std::time::Duration,
) -> Option<(Session, Option<String>)> {
    let was = networks::remove_side(home, address)?;
    let logged = retire_token_of(&was, SIGNED_OUT, local, wait).await;
    Some((was, logged))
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
        .ok_or_else(|| anyhow!("which node? `clpsi -a https://<node>` once: this home has no network yet, and the first is remembered"))?;
    let args = apps::NodeArgs {
        api,
        proxy: session.proxy.clone(),
        ca: session.ca.clone(),
        local: options.local,
        token: session.token.clone(),
    };
    // The first network this home is used with is remembered (with how it
    // is reached), so that `clpsi` alone works afterwards. A home that has
    // a network keeps it: another `-a` is for that run only, until somebody
    // signs in there. ONLY WHAT MAKES A NODE IS REMEMBERED: an address
    // clpsi refuses (or an authority it cannot read) would be the home's
    // network from then on, and every `clpsi` after it refused in the same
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
            unlock_vault_here(&vault)?;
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
                    // The passphrase clpsi keeps for the key opens it, where nothing was given. (Which one opens
                    // it is asked first: the export itself is tried ONCE, so that a wrong password is one wrong try.)
                    let kept = match std::env::var_os("CLPSI_PASSPHRASE") {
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
            match sign_out_beside(&home, &network, cli.node.local, RETIRE_WAIT).await {
                // (The key stays in the vault: the person imported it, and
                // another network's session may name it.)
                Some((session, logged)) => {
                    if let Some(line) = logged {
                        dev_log(&line);
                    }
                    println!(
                        "signed out of {network} (was {})",
                        session.user.unwrap_or_default()
                    )
                }
                None => println!("nobody was signed in on {network}"),
            }
            Ok(())
        }
        Command::Logout { .. } => {
            let home = Home::locate()?;
            let mut session = Session::load(&home);
            let logged = sign_out(&home, &mut session, cli.node.local, RETIRE_WAIT).await?;
            if let Some(line) = logged {
                dev_log(&line);
            }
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
                .await?;
            // A transaction of this call was applied: in which block (on
            // the error stream, so that the result alone is on the output).
            // A later call reads its write with `--at-least-block <number>`.
            said_applied(&context, &driver);
            // (One sent in the background that the network has not answered: said, not waited for.)
            driver.run_ended();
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
                    let vault = VaultClient::new(&home);
                    match vault.is_running() {
                        true => {
                            println!("the vault process runs (pid {})", pid.trim());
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
                            for taken in &status.taken {
                                println!("taken in while locked: {}", taken.account);
                            }
                            for account in &status.dropped {
                                println!("key roots dropped at the last unlock (they did not open): {account}");
                            }
                            if let Some(note) = vaultd::peer_check_note(cfg!(target_os = "linux")) {
                                println!("{note}");
                            }
                        }
                        false => println!(
                            "no vault process runs (one starts locked when a key is needed)"
                        ),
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
                    if vault.is_running() {
                        vault.lock_now()?;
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
                driver.run_ended();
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

/// `clpsi background [list | on <app> | off <app>]` on one account's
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

/// Signs in: the node gives a token for a signed `loginSys`; remembered,
/// in the place of the home's session ([`replace_session`]: the token of
/// the session it replaces is handed back to the node). Returns the
/// network's id.
async fn sign_in(context: &mut Context_, account: &str, key: &str) -> Result<String> {
    let session = sign_in_to(context, account, key).await?;
    let local = context.args.local;
    if let Some(line) = replace_session(&context.home, &session, local, RETIRE_WAIT).await? {
        dev_log(&line);
    }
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
    if let Some(line) = replace_beside(home, network, &signed, options.local, RETIRE_WAIT).await? {
        dev_log(&line);
    }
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
        // A person at this terminal with an account signed in: the vault's password is asked for HERE, before
        // the screen is taken over (a broker process and a view never ask for it).
        if !args.headless && context.session.key.is_some() {
            if let Err(error) = unlock_vault_here(&VaultClient::new(&context.home)) {
                eprintln!("clpsi: {error:#}");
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
                let (home, local) = (context.home.clone(), options.local);
                let logged = sign_out(&home, &mut context.session, local, RETIRE_WAIT).await?;
                if let Some(line) = logged {
                    dev_log(&line);
                }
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
    account: &str,
    machine: Option<String>,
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
    let wait = std::env::var("CLPSI_SIGNIN_TIMEOUT_S")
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

/// What `clpsi call` says of a transaction it sent, on the error stream:
/// the block the transaction is in, which the node's reply named.
fn applied_line(applied: &driver::LastApplied) -> String {
    format!("clpsi: applied in block {}", applied.block.number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_authority_is_given_as_ca_and_under_no_other_name() {
        let cli = Cli::try_parse_from(["clpsi", "--ca", "/some/authority", "whoami"])
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cli.node.ca.as_deref(), Some("/some/authority"));
        // After the command too, as every option of the node's.
        let cli = Cli::try_parse_from(["clpsi", "whoami", "--ca", "/some/authority"])
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cli.node.ca.as_deref(), Some("/some/authority"));
        // The spelling that was: no option of this tool.
        assert!(
            Cli::try_parse_from(["clpsi", "--cacert", "/some/ca.pem", "whoami"]).is_err(),
            "--cacert is still taken"
        );
    }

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
                "clpsi",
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
                "clpsi",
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
                "clpsi",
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
                "clpsi",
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

    #[test]
    fn clpsi_background_shows_the_apps_that_asked_and_switches_only_those() {
        // (A home of this test's own, removed when the test ends, however it ends.)
        struct OwnDir(PathBuf);
        impl Drop for OwnDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir =
            std::env::temp_dir().join(format!("clpsi-background-command-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _own = OwnDir(dir.clone());
        let switches = background::Switches::of(&Home(dir), "c0ffee", "alice7");
        // What the words typed after `clpsi` print, or are refused with, at the time `now_ms`.
        let typed = |words: &[&str], now_ms: u64| {
            let all: Vec<&str> = ["clpsi"].iter().chain(words).copied().collect();
            let Some(Command::Background { command }) = Cli::try_parse_from(all)
                .map_err(|error| error.to_string())?
                .command
            else {
                panic!("not `clpsi background`");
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
            std::env::temp_dir().join(format!("clpsi-main-test-{}-{name}", std::process::id()));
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
                token: None,
            },
            dev: HashMap::new(),
            at_least: 0,
            floor_file: None,
        };
        (context, crate::driver::tests::OwnHome(dir))
    }

    /// Alice's session on the node at `api`: with a token, and with no key
    /// (so nothing of a vault is touched when it is signed out of).
    fn alices_session(api: &str) -> Session {
        Session {
            api: Some(api.to_string()),
            chain: Some("c0ffee".to_string()),
            user: Some("alice".to_string()),
            token: Some("alices-session".to_string()),
            ..Session::default()
        }
    }

    /// Bob's session on the node at `api`, as a new sign-in gives it.
    fn bobs_session(api: &str) -> Session {
        Session {
            user: Some("bob".to_string()),
            token: Some("bobs-session".to_string()),
            ..alices_session(api)
        }
    }

    /// A NEW SIGN-IN HANDS THE TOKEN IT REPLACED BACK TO THAT TOKEN'S NODE,
    /// ONCE IT STANDS: alice was signed in on one network and bob signs
    /// in on another. The old network's node gets `POST /logout` with
    /// alice's token, the new network's node gets nothing, and while the
    /// old one is asked the home's session file holds bob's token
    /// already. (The old token was only dropped, and stayed good for its
    /// thirty days.)
    ///
    /// FAULTS CAUGHT: the old token dropped as it was; handed to the new
    /// session's node; the new token handed back in its place; handed
    /// back before the new sign-in stood.
    #[tokio::test]
    async fn a_new_sign_in_hands_the_token_it_replaced_back_to_its_node_once_it_stands() {
        let (context, _home) = a_new_home("replaced");
        let home = context.home;
        let stood = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (said, looked) = (stood.clone(), home.clone());
        let (old, asked, whole) = crate::node::tests::node_playing(move |_, _| {
            // (Whose token the home holds while the node is asked.)
            said.lock().unwrap().push(Session::load(&looked).token);
            ("200 OK", String::new(), b"{}".to_vec())
        })
        .await;
        let (new, others, _) =
            crate::node::tests::node_playing(|_, _| ("200 OK", String::new(), b"{}".to_vec()))
                .await;
        alices_session(&format!("http://{}/", old.root_authority()))
            .save(&home)
            .unwrap();
        let bobs = bobs_session(&format!("http://{}/", new.root_authority()));
        replace_session(&home, &bobs, false, RETIRE_WAIT)
            .await
            .unwrap();
        let (asked, others) = (asked.lock().unwrap(), others.lock().unwrap());
        assert_eq!(
            (asked.as_slice(), others.as_slice()),
            (
                ["POST /logout HTTP/1.1".to_string()].as_slice(),
                [].as_slice()
            )
        );
        let request = String::from_utf8_lossy(&whole.lock().unwrap()[0]).to_lowercase();
        assert!(
            request.contains("authorization: bearer alices-session"),
            "{request}"
        );
        assert_eq!(
            stood.lock().unwrap().as_slice(),
            [Some("bobs-session".to_string())]
        );
    }

    /// NOTHING IS RETIRED WHERE THE NEW TOKEN IS THE OLD ONE (retiring it
    /// would end the sign-in that stands), and nothing where nobody was
    /// signed in: the node is not asked.
    ///
    /// FAULTS CAUGHT: the token retired though it is the new one too; a
    /// node asked to retire a token nobody had.
    #[tokio::test]
    async fn nothing_is_retired_where_the_token_is_the_same_or_nobody_was_signed_in() {
        for (what, name) in [
            ("the same token", "replaced-same"),
            ("nobody", "replaced-nobody"),
        ] {
            let (context, _home) = a_new_home(name);
            let home = context.home;
            let (node, asked, _) =
                crate::node::tests::node_playing(|_, _| ("200 OK", String::new(), b"{}".to_vec()))
                    .await;
            let api = format!("http://{}/", node.root_authority());
            let was = match what {
                "nobody" => Session {
                    user: None,
                    token: None,
                    ..alices_session(&api)
                },
                _ => alices_session(&api),
            };
            was.save(&home).unwrap();
            // (Signed in again as alice, and the node gave the token it gave before.)
            replace_session(&home, &alices_session(&api), false, RETIRE_WAIT)
                .await
                .unwrap();
            assert_eq!(asked.lock().unwrap().as_slice(), [""; 0], "{what}");
        }
    }

    /// A NODE THAT FAILS DOES NOT UNDO A NEW SIGN-IN, and the developer's
    /// log gets a line that says the replaced token stayed, in words of
    /// its own. A node that never answers is waited for as long as the
    /// caller says and no longer.
    ///
    /// FAULTS CAUGHT: the line a sign-out's; the sign-in failed with the
    /// node, or not written where the node fails; the caller's wait not
    /// handed on.
    #[tokio::test]
    async fn a_node_that_fails_does_not_undo_a_new_sign_in_and_the_log_says_which_token_stayed() {
        let (context, _home) = a_new_home("replaced-refused");
        let home = context.home;
        let (node, _, _) = crate::node::tests::node_playing(|_, _| {
            ("500 Internal Server Error", String::new(), Vec::new())
        })
        .await;
        let api = format!("http://{}/", node.root_authority());
        alices_session(&api).save(&home).unwrap();
        let logged = replace_session(&home, &bobs_session(&api), false, RETIRE_WAIT).await;
        assert_eq!(
            logged.unwrap().as_deref(),
            Some(
                "a replaced session's token could not be retired: \
                 the node answered 500 Internal Server Error"
            )
        );
        assert_eq!(Session::load(&home).token.as_deref(), Some("bobs-session"));

        // (A node that takes the connection and never says a word.)
        let (context, _home) = a_new_home("replaced-silent");
        let home = context.home;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        let api = format!("http://psibase.localhost:{port}/");
        alices_session(&api).save(&home).unwrap();
        let wait = std::time::Duration::from_millis(200);
        let bound = std::time::Duration::from_secs(3);
        let bobs = bobs_session(&api);
        let ended = tokio::time::timeout(bound, replace_session(&home, &bobs, false, wait)).await;
        assert!(ended.is_ok(), "the new sign-in waited on the node");
    }

    /// `clpsi login --network` OVER A SESSION BESIDE THE HOME'S OWN: the
    /// token it replaced is handed back to that network's node, once the
    /// new session is kept there.
    ///
    /// FAULTS CAUGHT: that token dropped as it was; handed back before
    /// the new session was kept.
    #[tokio::test]
    async fn a_new_sign_in_beside_hands_the_token_it_replaced_back_once_it_is_kept() {
        let (context, _home) = a_new_home("replaced-beside");
        let home = context.home;
        let kept = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let place = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let (said, looked, at) = (kept.clone(), home.clone(), place.clone());
        let (node, asked, _) = crate::node::tests::node_playing(move |_, _| {
            // (Whose token is kept for that network while its node is asked.)
            let beside = networks::side(&looked, &at.lock().unwrap());
            said.lock()
                .unwrap()
                .push(beside.and_then(|session| session.token));
            ("200 OK", String::new(), b"{}".to_vec())
        })
        .await;
        let address = node.root_authority();
        *place.lock().unwrap() = address.clone();
        let api = format!("http://{address}/");
        networks::save_side(&home, &address, &alices_session(&api)).unwrap();
        replace_beside(&home, &address, &bobs_session(&api), false, RETIRE_WAIT)
            .await
            .unwrap();
        assert_eq!(asked.lock().unwrap().as_slice(), ["POST /logout HTTP/1.1"]);
        assert_eq!(
            kept.lock().unwrap().as_slice(),
            [Some("bobs-session".to_string())]
        );
    }

    /// `sign_in` ITSELF, AS `clpsi login` AND A TERMINAL'S SWITCH RUN IT,
    /// HANDS THE TOKEN IT REPLACES BACK ONCE THE NEW SIGN-IN STANDS. The
    /// home holds alice's session of an earlier sign-in, and she signs in
    /// again with her key on a node that gives another token. (The key is
    /// in a vault of this test's own, which stands for the home's vault
    /// process: `sign_in` makes its own client.) The node is asked, in
    /// this order, which network it is, for the sign-in, and to retire
    /// the OLD token; and while it is asked the last, the home's file
    /// holds the new token already.
    ///
    /// FAULTS CAUGHT: the session written and the old token dropped (as
    /// it was); the old token handed back before the new sign-in stands.
    #[tokio::test]
    async fn sign_in_hands_the_token_it_replaces_back_once_the_new_sign_in_stands() {
        let (mut context, _home) = a_new_home("sign-in-over");
        let vault = VaultClient::of_a_test(&context.home);
        vault.generate("alice", "a passphrase").unwrap();
        vault.unlock("alice", "a passphrase").unwrap();
        // (A check of the stage: an unlocked key is asked for nothing, so
        // no passphrase is looked for anywhere.)
        assert!(vault.is_unlocked("alice"));
        let _stands = vault.stands_for_its_home();
        let stood = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (said, looked) = (stood.clone(), context.home.clone());
        let (node, _, whole) = crate::node::tests::node_playing(move |line, _| {
            let body = match line {
                "GET /common/chainid HTTP/1.1" => format!("\"{}\"", "c0".repeat(32)),
                "POST /login HTTP/1.1" => r#"{"access_token":"the-new-token"}"#.to_string(),
                _ => {
                    // (Whose token the home holds while the node is asked for more.)
                    said.lock().unwrap().push(Session::load(&looked).token);
                    "{}".to_string()
                }
            };
            ("200 OK", String::new(), body.into_bytes())
        })
        .await;
        let api = format!("http://{}/", node.root_authority());
        alices_session(&api).save(&context.home).unwrap();
        context.session = Session::load(&context.home);
        context.args.api = api;
        context.args.token = context.session.token.clone();
        sign_in(&mut context, "alice", "alice").await.unwrap();
        // Each request's first line, and the token the last one carried.
        let whole = whole.lock().unwrap();
        let text = |request: &Vec<u8>| String::from_utf8_lossy(request).to_string();
        let asked: Vec<String> = whole
            .iter()
            .map(|request| text(request).lines().next().unwrap_or_default().to_string())
            .collect();
        let retired = whole.last().and_then(|request| {
            text(request).lines().find_map(|header| {
                let header = header.to_lowercase();
                header.strip_prefix("authorization: ").map(str::to_string)
            })
        });
        assert_eq!(
            (asked.join(", "), retired.as_deref()),
            (
                "GET /common/chainid HTTP/1.1, POST /login HTTP/1.1, POST /logout HTTP/1.1"
                    .to_string(),
                Some("bearer alices-session")
            )
        );
        assert_eq!(
            stood.lock().unwrap().as_slice(),
            [Some("the-new-token".to_string())]
        );
    }

    /// A SIGN-OUT HANDS THE SESSION'S TOKEN BACK TO THE NODE (`POST
    /// /logout` at transact, with it as the bearer), ONCE THE HOME HAS
    /// FORGOTTEN THE SESSION: while the node is asked, the home's session
    /// file says nobody already. (The token was only forgotten, and stayed
    /// good for its thirty days.)
    ///
    /// FAULTS CAUGHT: the token forgotten as it was; handed back before
    /// the home forgot the session; the request made at another host, or
    /// without the token; the token left in the home's session file.
    #[tokio::test]
    async fn a_sign_out_hands_the_token_back_to_the_node_once_the_home_has_forgotten_it() {
        let (context, _home) = a_new_home("sign-out");
        let home = context.home;
        let who = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (said, looked) = (who.clone(), home.clone());
        let (node, asked, whole) = crate::node::tests::node_playing(move |_, _| {
            // (Who the home says is signed in while the node is asked.)
            said.lock().unwrap().push(Session::load(&looked).user);
            ("200 OK", String::new(), b"{}".to_vec())
        })
        .await;
        let session = alices_session(&format!("http://{}/", node.root_authority()));
        session.save(&home).unwrap();
        let mut session = Session::load(&home);
        sign_out(&home, &mut session, false, RETIRE_WAIT)
            .await
            .unwrap();
        assert_eq!(asked.lock().unwrap().as_slice(), ["POST /logout HTTP/1.1"]);
        let request = String::from_utf8_lossy(&whole.lock().unwrap()[0]).to_lowercase();
        assert!(
            request.contains("host: transact.psibase.localhost"),
            "{request}"
        );
        assert!(
            request.contains("authorization: bearer alices-session"),
            "{request}"
        );
        assert_eq!(who.lock().unwrap().as_slice(), [None]);
        assert_eq!(Session::load(&home).token, None);
    }

    /// A NODE THAT FAILS DOES NOT STOP A SIGN-OUT, and the developer's log
    /// gets a line that says the token stayed: a node that refuses; one
    /// that never answers, which is waited for as long as the caller says
    /// and no longer; and an address that makes no node.
    ///
    /// FAULTS CAUGHT: the sign-out failed with the node, or given up
    /// where the node failed; nothing logged for a refusal; the node
    /// waited for without end; nothing logged for the wait, or for an
    /// address that makes no node.
    #[tokio::test]
    async fn a_node_that_fails_does_not_stop_a_sign_out_and_the_log_says_that_the_token_stayed() {
        const STAYED: &str = "a signed-out session's token could not be retired: ";
        let (context, _home) = a_new_home("sign-out-refused");
        let home = context.home;
        let (node, _, _) = crate::node::tests::node_playing(|_, _| {
            ("500 Internal Server Error", String::new(), Vec::new())
        })
        .await;
        let session = alices_session(&format!("http://{}/", node.root_authority()));
        session.save(&home).unwrap();
        let mut session = Session::load(&home);
        let logged = sign_out(&home, &mut session, false, RETIRE_WAIT).await;
        assert_eq!(
            logged.unwrap(),
            Some(format!(
                "{STAYED}the node answered 500 Internal Server Error"
            ))
        );
        assert_eq!(Session::load(&home).user, None);

        // (A node that takes the connection and never says a word.)
        let (context, _home) = a_new_home("sign-out-silent");
        let home = context.home;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        let session = alices_session(&format!("http://psibase.localhost:{port}/"));
        session.save(&home).unwrap();
        let mut session = Session::load(&home);
        let wait = std::time::Duration::from_millis(200);
        let bound = std::time::Duration::from_secs(3);
        let ended = tokio::time::timeout(bound, sign_out(&home, &mut session, false, wait)).await;
        let logged = ended.expect("the sign-out waited on the node");
        assert_eq!(
            logged.unwrap(),
            Some(format!("{STAYED}the node did not answer in 200ms"))
        );

        let (context, _home) = a_new_home("sign-out-no-node");
        let home = context.home;
        alices_session("nowhere").save(&home).unwrap();
        let mut session = Session::load(&home);
        let logged = sign_out(&home, &mut session, false, RETIRE_WAIT).await;
        let logged = logged.unwrap().unwrap_or_default();
        assert!(
            logged.starts_with(&format!("{STAYED}not a node address: nowhere")),
            "{logged}"
        );
    }

    /// `clpsi logout --network`: THE SESSION BESIDE THE HOME'S OWN is
    /// forgotten, and its token is handed back to that network's node.
    ///
    /// FAULT CAUGHT: that token forgotten as it was.
    #[tokio::test]
    async fn signing_out_of_a_network_beside_hands_its_token_back_to_that_networks_node() {
        let (context, _home) = a_new_home("sign-out-beside");
        let home = context.home;
        let (node, asked, _) =
            crate::node::tests::node_playing(|_, _| ("200 OK", String::new(), b"{}".to_vec()))
                .await;
        let address = node.root_authority();
        let beside = alices_session(&format!("http://{address}/"));
        networks::save_side(&home, &address, &beside).unwrap();
        // (A check of the stage: somebody was signed in there.)
        assert!(sign_out_beside(&home, &address, false, RETIRE_WAIT)
            .await
            .is_some());
        assert_eq!(asked.lock().unwrap().as_slice(), ["POST /logout HTTP/1.1"]);
    }

    /// What a person reads who signs in with tkbznonku's number's text.
    const NUMBER_REFUSED: &str =
        "not an account name: #lahl5g6q6hxia (that is an account's number: sign in with its name)";

    /// At both doors a number's text is told what it is and what to type;
    /// a text that is neither a name nor a number is only refused.
    #[tokio::test]
    async fn a_numbers_text_is_told_to_sign_in_with_the_name_and_no_other_text_is() {
        let (mut context, _home) = a_new_home("number-said");
        let options = Cli::try_parse_from(["clpsi", "whoami"])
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

    /// On a new home, `clpsi login tkbznonku --key k1 --api
    /// https://127.0.0.1:1` is refused (a node's address is a domain name),
    /// and the home has no network afterwards.
    #[test]
    fn a_new_homes_first_address_is_remembered_only_if_it_makes_a_node() {
        let (context, _home) = a_new_home("first-address");
        let home = context.home;
        let with = |api: &str| {
            Cli::try_parse_from(["clpsi", "--api", api, "whoami"])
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

    /// `clpsi login <account>` (and the sign-in screen's last step, which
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
            format!("{named:#}").starts_with("`clpsi key import <file> --name=k1` first"),
            "{named:#}"
        );
        assert!(context.session.user.is_none(), "somebody is signed in");
        assert_eq!(held_by(&context.home), [""; 0], "something was kept");
    }

    /// `clpsi login <account> --network <address>`.
    #[tokio::test]
    async fn a_sign_in_on_another_network_is_for_an_accounts_name_too() {
        let (context, _home) = a_new_home("beside-name");
        let options = Cli::try_parse_from(["clpsi", "whoami"])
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
