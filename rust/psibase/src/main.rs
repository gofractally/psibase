use anyhow::{anyhow, Context};
use chrono::{Duration, Utc};
use clap::{Args, FromArgMatches, Parser, Subcommand};
use dialoguer::{console::Term, Confirm};
use flate2::write::GzEncoder;

use futures::{
    future::{join_all, try_join_all},
    stream::FuturesUnordered,
    StreamExt,
};
use indicatif::{ProgressBar, ProgressStyle};
use psibase::services::{accounts, packages, sites, staged_tx, transact, x_packages};
use psibase::{
    account, apply_proxy, as_json, compress_content, fetch_packages, get_installed_manifest,
    get_local_manifest, get_manifest, get_package_sources, get_schemas, login_action,
    new_account_action, new_account_key_action, new_account_owned_action, preapprove_action,
    push_at_head, push_transaction_optimistic, reg_server, set_auth_service_action,
    set_code_action, set_key_action, set_owner_action, sign_transaction, AccountName,
    AccountNumber, Action, ActionFormatter, AnyPrivateKey, AnyPublicKey, ChainUrl,
    DirectoryRegistry, EssentialServices, FileSetRegistry, FilteredRegistry, HTTPRegistry,
    HttpSchemaFetcher, JointRegistry, LocalPackageInfo, Meta, NullSchemaFetcher, PackageDataFile,
    PackageList, PackageOp, PackageOpFull, PackageOrigin, PackagePreference, PackageRef,
    PackageRegistry, PackagedService, PrettyAction, ReplayMode, SchemaFetcher, SchemaMap,
    ServiceInfo, ServiceWrapper, StagedUpload, Tapos, TimePointSec, TraceFormat, Transaction,
    TransactionBuilder, TransactionTrace, Version,
};
use regex::Regex;
use reqwest::Url;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{metadata, read_dir, File};
use std::io::{BufReader, Read, Seek};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use tower::Service;

use psibase::cli::config::{handle_cli_config_cmd, read_host_url, ConfigCommand};
use psibase::cli::key::{handle_cli_key_cmd, KeyCommand};

/// Basic commands
#[derive(Parser, Debug)]
// The top level has its own --help and help to support external commands.
// Disable clap's duplicates before command.build() validates the parser.
#[clap(author, version, about, long_about = None, disable_help_flag = true, disable_help_subcommand = true)]
struct BasicArgs {
    /// Print help
    #[clap(short = 'h', long, num_args=0.., value_name="COMMAND")]
    help: Option<Vec<OsString>>,

    #[clap(subcommand)]
    command: Option<Command>,
}
/// Interact with a running psinode
#[derive(Args, Debug)]
#[clap(long_about = None)]
struct NodeArgs {
    /// API Endpoint URL (ie https://psibase-api.example.com) or a Host Alias (ie prod, dev). See `psibase config --help` for more details.
    #[clap(
        short = 'a',
        long,
        value_name = "URL_OR_HOST_ALIAS",
        env = "PSINODE_URL",
        default_value = "http://psibase.localhost:8080/",
        value_parser = parse_api_endpoint
    )]
    api: Url,

    /// HTTP proxy
    #[clap(long, value_name = "URL")]
    proxy: Option<Url>,

    /// Who is asking, as `psibase login` printed it (`Bearer <token>`, or
    /// the token alone). A node that serves only its own users refuses
    /// queries that come without one.
    #[clap(
        long,
        value_name = "TOKEN",
        env = "PSIBASE_TOKEN",
        hide_env_values = true
    )]
    token: Option<String>,

    /// A certificate authority to trust besides the system's: the
    /// directory that holds its `ca.pem`, or a PEM file. For a network
    /// whose certificate is signed by an authority of its own.
    #[clap(long, value_name = "DIR_OR_FILE", env = "PSIBASE_CA")]
    ca: Option<PathBuf>,
}

/// transaction-related Args
#[derive(Args, Debug)]
#[clap(long_about = None)]
struct TxArgs {
    /// Controls how transaction traces are reported. Possible values are
    /// error, stack, full, json, or reply (the whole reply of the push)
    #[clap(long, value_name = "FORMAT", default_value = "stack")]
    trace: TraceFormat,

    /// Controls whether the transaction's console output is shown
    #[clap(long, action=clap::ArgAction::Set, num_args=0..=1, require_equals=true, default_value="true", default_missing_value="true")]
    console: bool,
}

/// transaction-related Args
#[derive(Args, Debug)]
#[clap(long_about = None)]
struct SigArgs {
    /// Sign transactions with one or more keys.
    /// Each KEY may be a secp256k1 private key in WIF (K..., L... or 5...) or a
    /// file holding one (see `psibase key generate`), a path to a
    /// PEM/DER-encoded private key file, or a PKCS #11 URI.
    /// Prefer a file: a key typed on the command line stays in the shell's history.
    /// Which code checks a key's signature is read from the chain: from
    /// the record of an account that sends (or of one named with
    /// --key-of) where that account holds the key, otherwise from the
    /// node's list of the chain's key checkers.
    #[clap(short = 's', long, value_name = "KEY")]
    sign: Vec<AnyPrivateKey>,

    /// An account whose key a --sign key is, where it is not a sender: the
    /// account that owns the sender (e.g. the producer's account, whose
    /// key authorizes `root`). Repeatable.
    ///
    /// Its record is read for the checker stored with the key, and for a
    /// key it holds it decides: the senders' records are not looked at
    /// for that key. Two accounts named here that hold one key under
    /// different checkers cannot be signed for in one transaction; without
    /// this option the same holds among the senders.
    ///
    /// Name an account only where it is needed. If it holds the key under
    /// one checker and a sender holds the same key under another, the
    /// transaction is signed for the named account and the node refuses
    /// that sender's own actions: a transaction that passes without this
    /// option can fail with it.
    ///
    /// A record auth-sig still holds for an account that has since chosen
    /// another auth service is read like any other. The records of
    /// auth-multi (the member keys of a shared account) are not read by
    /// this tool, and this option does not reach them.
    #[clap(long, value_name = "ACCOUNT")]
    #[arg(value_parser = AccountNumber::from_exact)]
    key_of: Vec<AccountNumber>,

    /// Stages transactions instead of executing them immediately
    #[clap(long, value_name = "ACCOUNT")]
    #[arg(value_parser = AccountNumber::from_exact)]
    proposer: Option<AccountNumber>,

    /// Sign sequenced transactions: each carries a number of the sending
    /// account, higher than the last one it used, and is valid for 120
    /// blocks. Without this option a transaction expires 8 seconds after
    /// the chain's head block and the chain remembers it until then.
    /// Sequenced is chosen without being asked for when a key is a
    /// PKCS #11 URI: a token may ask for a PIN or a touch, which can take
    /// longer than 8 seconds. Sequenced transactions are sent one at a
    /// time.
    #[clap(long)]
    sequenced: bool,
}

/// account-related Args
#[derive(Args, Debug)]
#[clap(long_about = None)]
#[group(multiple = false)]
struct AccountArgs {
    /// Set the owner of the account
    #[clap(short = 'o', long, value_name = "ACCOUNT")]
    #[arg(value_parser = AccountNumber::from_exact)]
    owner: Option<AccountNumber>,

    /// Set the account to authenticate using this key, as both its owner
    /// and its active key. For an account that does not use auth-sig yet;
    /// one that does changes its keys with auth-sig's setActive and
    /// requestOwnerChange actions. VERIFIER=KEY chooses a verify service
    /// other than the default for the key (e.g. verify-br1=alice.pub);
    /// the account signs with -s KEY all the same: the checker stored
    /// with its key is read from its record.
    /// KEY may be a PEM/DER-encoded public key file, a PKCS #11 URI, or a
    /// secp256k1 private key in WIF or a file holding one, which stands for
    /// its public key.
    #[clap(short = 'k', long, value_name = "KEY")]
    key: Option<AnyPublicKey>,

    /// The account won't be secured; anyone can authorize as this
    /// account without signing. Caution: this option should not
    /// be used on production or public chains.
    #[clap(short = 'i', long)]
    insecure: bool,
}

#[derive(Args, Debug)]

struct BootArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    /// Sets the producer account to use this key for transaction authentication.
    /// KEY may be a PEM/DER-encoded public key file, a PKCS #11 URI, or a
    /// secp256k1 private key in WIF or a file holding one, which stands for
    /// its public key. What is the producers' (`root` and the accounts it
    /// owns) is authorized by the producer's account, so by this key.
    /// Without it the producer's account is on auth-any and the chain
    /// takes anything from anybody: a chain for tests.
    #[clap(short = 'k', long, value_name = "KEY")]
    account_key: Option<AnyPublicKey>,

    /// A key a node holds for the producer account until the person takes
    /// the account over with a key of their own: the account is left
    /// delegated to the account `fndrkey`, which has this key. KEY as for -k.
    #[clap(long, value_name = "KEY", conflicts_with = "account_key")]
    producer_account_key: Option<AnyPublicKey>,

    /// Sets the producer's block signing key: the public key of a key that
    /// the node holds, in any form that -k takes. It signs blocks and
    /// authorizes no transaction: it does not close a chain booted
    /// without -k.
    #[clap(long, value_name = "BLOCK_KEY")]
    block_key: Option<AnyPublicKey>,

    /// Sets the name of the block producer
    #[clap(short = 'p', long, value_name = "PRODUCER")]
    producer: AccountName,

    /// A URL or path to a package repository (repeatable)
    #[clap(long, value_name = "URL")]
    package_source: Vec<String>,

    services: Vec<OsString>,

    /// Seconds to prepare and submit boot transactions after package resolution
    #[clap(long, value_name = "SECONDS", default_value = "120", value_parser = clap::value_parser!(u32).range(1..=600))]
    boot_timeout: u32,

    /// Configure compression level for boot package file uploads
    /// (1=fastest, 11=most compression)
    #[clap(short = 'z', long, value_name = "LEVEL", default_value = "4", value_parser = clap::value_parser!(u32).range(1..=11))]
    compression_level: u32,
}

#[derive(Args, Debug)]
struct PushArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    /// Actions to push
    actions: Vec<PathBuf>,
}

#[derive(Args, Debug)]
struct CreateArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    #[command(flatten)]
    account_args: AccountArgs,

    /// Account to create
    account: AccountName,

    /// Sender to use when creating the account.
    #[clap(short = 'S', long, value_name = "SENDER", default_value = "root")]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,
}

#[derive(Args, Debug)]
struct ModifyArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    #[command(flatten)]
    account_args: AccountArgs,

    /// Account to modify
    account: AccountName,

    /// Create the account if it doesn't already exist
    #[clap(short = 'c', long)]
    create: bool,

    /// Sender to use when creating a new account
    #[clap(
        short = 'S',
        long,
        value_name = "SENDER",
        default_value = "root",
        requires = "create"
    )]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,
}

#[derive(Args, Debug)]
struct DeployArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    #[command(flatten)]
    account_args: AccountArgs,

    /// Account to deploy service on
    account: AccountName,

    /// Filename containing the service
    filename: String,

    /// Filename containing the schema
    schema: PathBuf,

    /// Create the account if it doesn't already exist
    #[clap(short = 'c', long)]
    create: bool,

    /// Register the service with HttpServer. This allows the service to host a
    /// website, serve RPC requests, and serve GraphQL requests.
    #[clap(short = 'p', long)]
    register_proxy: bool,

    /// Sender to use when creating the account.
    #[clap(
        short = 'S',
        long,
        value_name = "SENDER",
        default_value = "root",
        requires = "create"
    )]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,
}

#[derive(Args, Debug)]
struct UploadArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    /// Source filename to upload
    source: String,

    /// Destination path within service
    dest: Option<String>,

    /// MIME content type of file
    #[clap(short = 't', long, value_name = "MIME-TYPE")]
    content_type: Option<String>,

    /// Upload a directory recursively
    #[clap(short = 'r', long)]
    recursive: bool,

    /// Sender to use (required). Files are uploaded to this account's subdomain.
    #[clap(short = 'S', long, value_name = "SENDER", required = true)]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,

    /// Configure compression level
    /// (1=fastest, 11=most compression)
    #[clap(short = 'z', long, value_name = "LEVEL", default_value = "4", value_parser = clap::value_parser!(u32).range(1..=11))]
    compression_level: u32,
}

#[derive(Args, Debug)]
struct FilesArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    /// The directory of this computer: an app's folder (it holds psibase.json)
    /// or, for upload, any directory
    #[clap(required_unless_present = "stored")]
    dir: Option<PathBuf>,

    /// (deploy) Deploy a folder that is ALREADY in the account's files, by
    /// its path there (/todo-1), reading its psibase.json from the chain: no
    /// directory of this computer is needed. This is how an earlier
    /// release is rolled back to without its build
    #[clap(long, value_name = "PATH", conflicts_with_all = ["dir", "to", "objective"])]
    stored: Option<String>,

    /// The folder of the account's files it is (or becomes). Default: the
    /// directory's own name at the top of the account's files
    #[clap(long, value_name = "PATH")]
    to: Option<String>,

    /// The account whose files these are: the app's account. It sends and
    /// pays for every transaction
    #[clap(short = 'S', long, value_name = "ACCOUNT", required = true)]
    sender: AccountName,

    /// (upload) Store this file where a transaction can read it (the
    /// objective tier), by its path in the directory (repeatable). The
    /// code files that psibase.json names are stored there without being named
    /// here
    #[clap(long, value_name = "FILE")]
    objective: Vec<String>,
}

#[derive(Subcommand, Debug)]
enum FilesCommand {
    /// Upload a directory as a folder of an account's files
    ///
    /// Only what the chain does not have is sent. Hidden names (.git) are
    /// left out and links are not followed. A file named <name>.br is
    /// stored as the Brotli-compressed form of <name>.
    Upload(FilesArgs),

    /// Deploy an uploaded app folder: its code and its site, in one transaction
    ///
    /// Reads psibase.json of the directory, which must already be uploaded
    /// (files upload). Code the accounts already run is skipped; a release
    /// that changes only pages sets no code. Deploying an earlier folder
    /// again is the roll-back.
    Deploy(FilesArgs),

    /// List a deployed app folder in the app store, or bring its listing up to date
    ///
    /// Reads profile.json of the directory (the app's name, summary and
    /// category) and sends the store's `list` action as the app's account.
    /// The folder must be the one that is deployed: the store lists an app
    /// only with the site it has now. Send it after every deploy. A
    /// directory with no psibase.json is a listing only, for an account
    /// whose site was not deployed from a folder.
    List(FilesArgs),

    /// List a folder of an account's files (default: the top one, where
    /// its releases are)
    ///
    /// A folder that holds a psibase.json is marked as an app folder, and
    /// such a folder whose id is the id of the folder kept at /site as
    /// kept at /site. The mark is of the path: what the account's
    /// address serves is not read here.
    Ls(FilesLsArgs),

    /// Print the IPFS handle of each file: what the Files app names a
    /// file of those bytes by, and what names a package file
    ///
    /// One line for each file, as sha256sum writes one: the handle, two
    /// spaces, the file. No node is asked.
    Id(FilesIdArgs),
}

#[derive(Args, Debug)]
struct FilesIdArgs {
    /// The files
    #[clap(required = true, value_name = "FILE")]
    files: Vec<PathBuf>,
}

#[derive(Args, Debug)]
struct FilesLsArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    /// The folder to list, by its path in the account's files
    path: Option<String>,

    /// The account whose files these are
    #[clap(short = 'S', long, value_name = "ACCOUNT", required = true)]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,
}

#[derive(Args, Debug)]
struct PublishArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    /// Package files to publish
    packages: Vec<PathBuf>,

    /// Sender to use (required). Files are uploaded to this account's subdomain.
    #[clap(short = 'S', long, value_name = "SENDER", required = true)]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,
}

#[derive(Args, Debug)]
struct InstallArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    /// Packages to install
    #[clap(required = true)]
    packages: Vec<OsString>,

    /// A URL or path to a package repository (repeatable)
    #[clap(long, value_name = "URL")]
    package_source: Vec<String>,

    /// Sender to use for installing. The packages and all accounts
    /// that they create will be owned by this account.
    #[clap(short = 'S', long, value_name = "SENDER", default_value = "root")]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,

    /// Install the package even if it is already installed
    #[clap(long)]
    reinstall: bool,

    /// Instead of installing to the chain, install local packages to a single node
    #[clap(long)]
    local: bool,

    /// Automatically accept install confirmation
    #[clap(short = 'y', long)]
    yes: bool,

    /// Configure compression level to use for uploaded files
    /// (1=fastest, 11=most compression)
    #[clap(short = 'z', long, value_name = "LEVEL", default_value = "4", value_parser = clap::value_parser!(u32).range(1..=11))]
    compression_level: u32,
}

#[derive(Args, Debug)]
struct UpgradeArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    #[command(flatten)]
    sig_args: SigArgs,

    #[command(flatten)]
    tx_args: TxArgs,

    /// Packages to update
    packages: Vec<OsString>,

    /// A URL or path to a package repository (repeatable)
    #[clap(long, value_name = "URL")]
    package_source: Vec<String>,

    /// Sender to use for installing. The packages and all accounts
    /// that they create will be owned by this account.
    #[clap(short = 'S', long, value_name = "SENDER", default_value = "root")]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,

    /// Install the latest version
    #[clap(long)]
    latest: bool,

    /// Instead of installing to the chain, install local packages to a single node
    #[clap(long)]
    local: bool,

    /// Automatically accept install confirmation
    #[clap(short = 'y', long)]
    yes: bool,

    /// Configure compression level to use for uploaded files
    /// (1=fastest, 11=most compression)
    #[clap(short = 'z', long, value_name = "LEVEL", default_value = "4", value_parser = clap::value_parser!(u32).range(1..=11))]
    compression_level: u32,
}

#[derive(Args, Debug)]
struct ListArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    /// List all apps
    #[clap(long)]
    all: bool,
    /// List apps that are available in the repository, but not currently installed
    #[clap(long)]
    available: bool,
    /// List installed apps
    #[clap(long)]
    installed: bool,
    /// List installed apps that have updates available
    #[clap(long)]
    updates: bool,

    /// A URL or path to a package repository (repeatable)
    #[clap(long, value_name = "URL")]
    package_source: Vec<String>,

    /// Account that would install the packages
    #[clap(short = 'S', long, value_name = "SENDER", default_value = "root")]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,

    /// Search for node-local packages instead of on-chain packages
    #[clap(long)]
    local: bool,
}

#[derive(Args, Debug)]
struct SearchArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    /// Regular expressions to search for in package names and descriptions
    #[clap(required = true)]
    patterns: Vec<String>,

    /// A URL or path to a package repository (repeatable)
    #[clap(long, value_name = "URL")]
    package_source: Vec<String>,

    /// Account that would install the packages
    #[clap(short = 'S', long, value_name = "SENDER", default_value = "root")]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,
}

#[derive(Args, Debug)]
struct InfoArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    /// Packages to show
    #[clap(required = true)]
    packages: Vec<OsString>,

    /// A URL or path to a package repository (repeatable)
    #[clap(long, value_name = "URL")]
    package_source: Vec<String>,

    /// Account that would install the packages
    #[clap(short = 'S', long, value_name = "SENDER", default_value = "root")]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: AccountNumber,
}

#[derive(Args, Debug)]
struct LoginArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    /// Sign with this key (repeatable)
    #[clap(short = 's', long, value_name = "KEY")]
    sign: Vec<AnyPrivateKey>,

    /// An account whose key a --sign key is, where it is not the account
    /// logging in but one that owns it (repeatable). For a key it holds
    /// its record decides. Records of auth-multi are not read: see the
    /// same option of the commands that push transactions.
    #[clap(long, value_name = "ACCOUNT")]
    #[arg(value_parser = AccountNumber::from_exact)]
    key_of: Vec<AccountNumber>,

    /// The account logging in
    #[arg(value_parser = AccountNumber::from_exact)]
    user: AccountNumber,
}

#[derive(Args, Debug)]
struct ProveKeyArgs {
    #[command(flatten)]
    node_args: NodeArgs,

    /// The account the proof is for
    #[clap(long, value_name = "ACCOUNT")]
    #[arg(value_parser = AccountNumber::from_exact)]
    account: AccountNumber,

    /// The public key of a key that the node holds, in any form that
    /// `boot --block-key` takes
    #[clap(long, value_name = "KEY")]
    key: AnyPublicKey,

    /// The verify service the claim names, if not the default one for
    /// the key
    #[clap(long, value_name = "SERVICE")]
    #[arg(value_parser = AccountNumber::from_exact)]
    claim_service: Option<AccountNumber>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Boot a development chain
    Boot(BootArgs),

    /// Push a transaction to the chain
    Push(PushArgs),

    /// Create an account
    Create(CreateArgs),

    /// Modify an account
    #[command(mut_group("AccountArgs", |g| g.required(true)))]
    Modify(ModifyArgs),

    /// Deploy a service
    #[command(mut_group("AccountArgs", |g| g.requires("create")))]
    Deploy(DeployArgs),

    /// Upload a file to a service
    Upload(UploadArgs),

    /// Publish a package
    Publish(PublishArgs),

    /// Upload a directory to an account's files (the Files app), and
    /// deploy an app folder
    #[command(subcommand)]
    Files(FilesCommand),

    /// Install apps to the chain
    Install(InstallArgs),

    /// Upgrade apps
    Upgrade(UpgradeArgs),

    /// Prints a list of apps
    List(ListArgs),

    /// Find packages
    Search(SearchArgs),

    /// Shows package contents
    Info(InfoArgs),

    /// Login to a node
    ///
    /// Returns a bearer token that can used to access authenticated
    /// APIs. The token can only be used with the host that created
    /// it. The request must be signed with the same keys that the
    /// account would use for a transaction.
    Login(LoginArgs),

    /// Ask a node to prove that it holds a block signing key
    ///
    /// The node signs, with the key, a digest it makes from the account
    /// and the key's claim, and the reply is printed: the account, the
    /// claim, the digest and the proof. An account that registers the key
    /// as a candidate's block key gives the proof with it. The node is
    /// asked on its admin API.
    ProveKey(ProveKeyArgs),

    /// Setup the psibase local config file
    #[command(subcommand)]
    Config(ConfigCommand),

    /// Create a private key, or show a key in another form
    #[command(subcommand)]
    Key(KeyCommand),

    /// Print the id of each file as code: the id `deploy` stores it under
    ///
    /// The chain names code by the first 8 bytes of the SHA-256 of the
    /// bytes that are stored for it, and what is stored is the module
    /// COMPRESSED. This prints the id of what THIS build of the tool
    /// would store for the file: the module compressed exactly as
    /// `deploy` sends it. Another compressor, or another build of this
    /// one, can make other bytes of the same module, and so another id
    /// for the same program, which the chain allows. To compare deployed
    /// code with a build, compare the modules, never the ids.
    ///
    /// One line for each file, as sha256sum writes one: the id (its 8
    /// bytes as 16 hex digits, in lower case), two spaces, the file. No
    /// node is asked.
    CodeId(CodeIdArgs),

    /// Print help for the subcommands
    Help { command: Vec<OsString> },

    #[command(external_subcommand)]
    External(Vec<OsString>),
}

#[derive(Args, Debug)]
struct CodeIdArgs {
    /// The files: each a module as it was built, not compressed
    #[clap(required = true, value_name = "FILE")]
    files: Vec<PathBuf>,

    /// Write the 8 bytes of each id as they are, in the order of the
    /// files, and nothing else
    #[clap(long)]
    raw: bool,
}

/// `psibase code-id`: what it writes to standard output. The id of a file
/// is that of the code `deploy` sends for it: the module compressed as
/// [`set_code_action`] compresses one ([`psibase::compress_code`]), the
/// SHA-256 of that, its first 8 bytes ([`psibase::code_id`]). Every file
/// is read before anything is handed back: a file that cannot be read
/// fails the whole.
fn code_id_output(args: &CodeIdArgs) -> Result<Vec<u8>, anyhow::Error> {
    let mut out = Vec::new();
    for path in &args.files {
        let module =
            std::fs::read(path).with_context(|| format!("Cannot read {}", path.display()))?;
        let id = psibase::code_id(&Sha256::digest(psibase::compress_code(&module)).into());
        if args.raw {
            out.extend_from_slice(&id);
        } else {
            // In lower case, as an id is written wherever a person reads one.
            let hex: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
            out.extend_from_slice(format!("{hex}  {}\n", path.display()).as_bytes());
        }
    }
    Ok(out)
}

fn code_id(args: &CodeIdArgs) -> Result<(), anyhow::Error> {
    use std::io::Write;
    std::io::stdout().write_all(&code_id_output(args)?)?;
    Ok(())
}

fn store_sys(
    sender: AccountNumber,
    path: &str,
    content_type: &str,
    content: &[u8],
    compression_level: u32,
) -> Action {
    let (content, content_encoding) = compress_content(content, content_type, compression_level);

    sites::Wrapper::pack_from_to(sender, sites::SERVICE).storeSys(
        path.to_string().into(),
        content_type.to_string(),
        content_encoding,
        content.into(),
    )
}

/// The actions as they are sent: themselves, or, with a proposer, one
/// action that stages them.
fn proposed(
    actions: Vec<Action>,
    proposer: &Option<AccountNumber>,
    auto_exec: bool,
) -> Vec<Action> {
    match proposer {
        Some(proposer) => {
            vec![staged_tx::Wrapper::pack_from((*proposer).into()).propose(actions, auto_exec)]
        }
        None => actions,
    }
}

/// Sequenced transactions of this process go to the node one at a time:
/// one that arrived after a later one of its account had been applied
/// would be refused.
fn sequenced_turn() -> &'static futures::lock::Mutex<()> {
    static TURN: std::sync::OnceLock<futures::lock::Mutex<()>> = std::sync::OnceLock::new();
    TURN.get_or_init(Default::default)
}

/// Signs `actions` as one transaction against the node's head, read at
/// this moment, and pushes it to the same node (gofractally/psibase#2512).
/// Hash mode unless `--sequenced` was given or a key is a device's
/// (`ReplayMode::for_keys`). In hash mode the expiration is the head
/// block's time + 8 seconds, and a refusal of it is answered by reading
/// the head and signing again, once.
///
/// Each key's claim names the id of the code that checks it, read from
/// the same node at the same moment (doc/consensus/claims-build.md, 3.4):
/// the id stored with the key for a --key-of account or, where none of
/// those holds the key, for a sender (`psibase::SignsFor`); else the id
/// of the code the key type's checker account holds now. A refused push
/// names a key that signed as a key no account holds.
async fn sign_and_push<'a, F: SchemaFetcher + 'a>(
    base_url: &Url,
    client: &reqwest::Client,
    sig_args: &SigArgs,
    actions: Vec<Action>,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    let mode = ReplayMode::for_keys(sig_args.sequenced, &sig_args.sign);
    let _turn = match mode {
        ReplayMode::Sequenced => Some(sequenced_turn().lock().await),
        ReplayMode::Hash => None,
    };
    let signs_for = psibase::SignsFor::of_actions(&actions, &sig_args.key_of).with_key_of();
    push_at_head(
        base_url,
        client,
        &sig_args.sign,
        &signs_for,
        |head, keys| {
            Ok(sign_transaction(
                head.transaction(mode, actions.clone()),
                head,
                keys,
            )?)
        },
        false,
        fmt,
        console,
        progress,
        afmt,
    )
    .await
}

/// Pushes groups of transactions (a `TransactionBuilder`'s) in order,
/// each signed when its turn comes.
async fn push_action_groups<'a, F: SchemaFetcher + 'a>(
    base_url: &Url,
    client: &reqwest::Client,
    sig_args: &SigArgs,
    transaction_groups: Vec<(String, Vec<Vec<Action>>, bool)>,
    fmt: TraceFormat,
    console: bool,
    progress: &ProgressBar,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    let mut n = 0;
    for (label, transactions, carry) in transaction_groups {
        progress.set_message(label);
        if !carry {
            progress.inc(n);
            n = 0;
        }
        for actions in transactions {
            let result = sign_and_push(
                base_url,
                client,
                sig_args,
                actions,
                fmt,
                console,
                Some(progress),
                afmt,
            )
            .await;

            if let Err(err) = result {
                progress.abandon();
                return Err(err);
            }
            progress.inc(n);
            n = 0;
        }
        n += 1;
    }
    progress.inc(n);
    Ok(())
}

/// The bytes of a transaction's actions: what a progress bar counts.
fn actions_size(actions: &[Action]) -> usize {
    actions.iter().map(|a| a.rawData.len()).sum()
}

fn make_spinner() -> ProgressBar {
    let progress = ProgressBar::new_spinner().with_style(
        ProgressStyle::with_template("{spinner}{msg}")
            .unwrap()
            .tick_strings(&["⏳ ", "⌛ ", ""]),
    );
    progress.enable_steady_tick(core::time::Duration::from_millis(500));
    progress
}

/// Ends a spinner with its last word as a line of standard error. (The
/// spinner's own last message has no line end, and is not written at
/// all where standard error is not a terminal.)
fn said(progress: ProgressBar, message: &str) {
    progress.finish_and_clear();
    eprintln!("{message}");
}

fn finish_progress(sig_args: &SigArgs, progress: ProgressBar, num_transactions: usize) {
    if sig_args.proposer.is_some() {
        said(
            progress,
            &format!(
                "Proposed {} transaction{}",
                num_transactions,
                if num_transactions == 1 { "" } else { "s" }
            ),
        );
    } else {
        said(progress, "Ok");
    }
}

async fn push(mut args: PushArgs) -> Result<(), anyhow::Error> {
    let client = build_client(&args.node_args).await?;
    let mut actions: Vec<PrettyAction> = Vec::new();

    if args.actions.is_empty() {
        args.actions.push("-".to_string().into());
    }

    for file in args.actions {
        let contents = if file.as_os_str() == "-" {
            std::io::read_to_string(std::io::stdin().lock())?
        } else {
            std::io::read_to_string(
                File::open(&file).with_context(|| format!("Cannot open {}", file.display()))?,
            )?
        };
        let mut new_actions: Vec<PrettyAction> = psio::from_ijson(&contents)?;
        actions.append(&mut new_actions);
    }

    let progress = make_spinner();
    progress.set_message("Preparing transaction");

    let mut schemas = SchemaMap::new();

    for action in &actions {
        let service = action.service.into();
        if !schemas.contains_key(&service) {
            schemas.insert(
                service,
                crate::as_json(
                    client.get(
                        packages::SERVICE
                            .url(&args.node_args.api)?
                            .join(&psibase::schema_path(service))?,
                    ),
                )
                .await
                .map_err(|error| {
                    if format!("{error:#}").contains("404") {
                        anyhow!(
                            "no schema is registered for {}: an action's arguments cannot be packed without one (packages.setSchema, sent by the service's account, registers it). The node said: {error}",
                            action.service
                        )
                    } else {
                        error
                    }
                })?,
            );
        }
    }

    let actions: Vec<Action> = actions
        .into_iter()
        .map(|act| act.into_action(&schemas))
        .collect::<Result<_, _>>()?;

    let actions = proposed(actions, &args.sig_args.proposer, true);

    progress.set_message("Pushing transaction");

    let afmt = ActionFormatter::with_schemas(
        schemas,
        HttpSchemaFetcher {
            client: &client,
            base_url: &args.node_args.api,
        },
    );

    sign_and_push(
        &args.node_args.api,
        &client,
        &args.sig_args,
        actions,
        args.tx_args.trace,
        args.tx_args.console,
        Some(&progress),
        &afmt,
    )
    .await?;

    finish_progress(&args.sig_args, progress, 1);
    Ok(())
}

impl AccountArgs {
    fn create(&self, sender: AccountNumber, account: AccountName, actions: &mut Vec<Action>) {
        if let Some(preapprove) = preapprove_action(sender, account.number()) {
            actions.push(preapprove)
        }

        if let Some(key) = &self.key {
            actions.push(new_account_key_action(sender, account, key))
        } else if self.insecure {
            actions.push(new_account_action(sender, account));
        } else {
            actions.push(new_account_owned_action(
                sender,
                account,
                self.owner.map_or(sender, |owner| owner.into()),
            ));
        }
    }
}

async fn create(args: &CreateArgs) -> Result<(), anyhow::Error> {
    let client = build_client(&args.node_args).await?;
    let mut actions: Vec<Action> = Vec::new();

    args.account_args
        .create(args.sender, args.account, &mut actions);

    let progress = make_spinner();
    progress.set_message("Preparing transaction");

    let actions = proposed(actions, &args.sig_args.proposer, true);

    progress.set_message(format!("Creating {}", args.account));

    let afmt = ActionFormatter::new(HttpSchemaFetcher {
        client: &client,
        base_url: &args.node_args.api,
    });

    sign_and_push(
        &args.node_args.api,
        &client,
        &args.sig_args,
        actions,
        args.tx_args.trace,
        args.tx_args.console,
        Some(&progress),
        &afmt,
    )
    .await?;

    finish_progress(&args.sig_args, progress, 1);
    Ok(())
}

async fn modify(args: &ModifyArgs) -> Result<(), anyhow::Error> {
    let client = build_client(&args.node_args).await?;
    let mut actions: Vec<Action> = Vec::new();

    if args.create {
        if let Some(preapprove) = preapprove_action(args.sender.into(), args.account.into()) {
            actions.push(preapprove)
        }
        actions.push(psibase::new_account_owned_action_with_mode(
            args.sender,
            args.account,
            args.sender,
            accounts::NewAccountMode::KeepExisting,
        ))
    }

    if args.account_args.insecure {
        actions.push(set_auth_service_action(
            args.account.into(),
            account!("auth-any"),
        ));
    } else if let Some(key) = &args.account_args.key {
        actions.push(set_key_action(args.account.into(), &key));
        actions.push(set_auth_service_action(
            args.account.into(),
            key.auth_service(),
        ));
    } else if let Some(owner) = args.account_args.owner {
        actions.push(set_owner_action(args.account.into(), owner.into()))
    }

    let progress = make_spinner();
    progress.set_message("Preparing transaction");

    let actions = proposed(actions, &args.sig_args.proposer, true);

    progress.set_message(format!("Setting auth for {}", args.account));

    let afmt = ActionFormatter::new(HttpSchemaFetcher {
        client: &client,
        base_url: &args.node_args.api,
    });

    sign_and_push(
        &args.node_args.api,
        &client,
        &args.sig_args,
        actions,
        args.tx_args.trace,
        args.tx_args.console,
        Some(&progress),
        &afmt,
    )
    .await?;
    finish_progress(&args.sig_args, progress, 1);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn deploy(args: &DeployArgs) -> Result<(), anyhow::Error> {
    let client = build_client(&args.node_args).await?;
    let wasm = std::fs::read(args.filename.clone())
        .with_context(|| format!("Can not read {}", args.filename))?;
    let schema: psibase::ServiceSchema = psio::from_ijson(
        &std::fs::read_to_string(&args.schema)
            .with_context(|| format!("Can not read {}", args.schema.display()))?,
    )?;

    let mut actions: Vec<Action> = Vec::new();

    // This happens before the set_code as a safety measure.
    // If the set_code was first, and the user didn't actually
    // have the matching private key, then the transaction would
    // lock out the user. Putting this before the set_code causes
    // the set_code to require the private key, failing the transaction
    // if the user doesn't have it.
    if args.create {
        args.account_args
            .create(args.sender, args.account, &mut actions)
    }

    actions.push(set_code_action(args.account.into(), wasm));
    actions.push(packages::Wrapper::pack_from(args.account.into()).setSchema(schema));

    if args.register_proxy {
        actions.push(reg_server(args.account.into(), args.account.into()));
    }

    let progress = make_spinner();
    progress.set_message("Preparing transaction");

    let actions = proposed(actions, &args.sig_args.proposer, true);

    let afmt = ActionFormatter::new(HttpSchemaFetcher {
        client: &client,
        base_url: &args.node_args.api,
    });

    sign_and_push(
        &args.node_args.api,
        &client,
        &args.sig_args,
        actions,
        args.tx_args.trace,
        args.tx_args.console,
        Some(&progress),
        &afmt,
    )
    .await?;
    finish_progress(&args.sig_args, progress, 1);
    Ok(())
}

async fn upload(args: &UploadArgs) -> Result<(), anyhow::Error> {
    let client = build_client(&args.node_args).await?;
    let deduced_content_type = match &args.content_type {
        Some(t) => t.clone(),
        None => {
            let guess = mime_guess::from_path(&args.source);
            let Some(t) = guess.first() else {
                return Err(anyhow!(format!("Unknown mime type: {}", args.source)));
            };
            t.essence_str().to_string()
        }
    };

    let progress = make_spinner();
    progress.set_message("Preparing transaction");

    let normalized_dest = if let Some(d) = &args.dest {
        if d.starts_with('/') {
            d.to_string()
        } else {
            "/".to_string() + d.as_str()
        }
    } else {
        "/".to_string()
            + Path::new(&args.source)
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
    };

    let actions = vec![store_sys(
        args.sender.into(),
        &normalized_dest,
        &deduced_content_type,
        &std::fs::read(&args.source).with_context(|| format!("Can not read {}", args.source))?,
        args.compression_level,
    )];
    let actions = proposed(actions, &args.sig_args.proposer, true);

    let afmt = ActionFormatter::new(HttpSchemaFetcher {
        client: &client,
        base_url: &args.node_args.api,
    });

    sign_and_push(
        &args.node_args.api,
        &client,
        &args.sig_args,
        actions,
        args.tx_args.trace,
        args.tx_args.console,
        Some(&progress),
        &afmt,
    )
    .await?;
    finish_progress(&args.sig_args, progress, 1);
    Ok(())
}

fn fill_tree(
    sender: AccountNumber,
    actions: &mut Vec<(String, Action)>,
    dest: &str,
    source: &str,
    top: bool,
    compression_level: u32,
) -> Result<(), anyhow::Error> {
    let md = metadata(source)?;
    if md.is_file() {
        let guess = mime_guess::from_path(source);
        if let Some(t) = guess.first() {
            eprintln!("{} <=== {}   {}", dest, source, t.essence_str());
            actions.push((
                dest.to_owned(),
                store_sys(
                    sender,
                    dest,
                    t.essence_str(),
                    &std::fs::read(source).with_context(|| format!("Can not read {}", source))?,
                    compression_level,
                ),
            ));
        } else {
            if top {
                return Err(anyhow!("Unknown mime type: {}", source));
            } else {
                eprintln!("Skip unknown mime type: {}", source);
            }
        }
    } else if md.is_dir() {
        for path in read_dir(source)? {
            let path = path?;
            let d = dest.to_owned() + "/" + path.file_name().to_str().unwrap();
            fill_tree(
                sender,
                actions,
                &d,
                path.path().to_str().unwrap(),
                false,
                compression_level,
            )?;
        }
    } else {
        if top {
            return Err(anyhow!("{} is not a file or directory", source));
        } else {
            eprintln!("Skip {}", source);
        }
    }
    Ok(())
}

async fn monitor_trx<F: SchemaFetcher>(
    args: &UploadArgs,
    client: &reqwest::Client,
    files: Vec<String>,
    actions: Vec<Action>,
    progress: ProgressBar,
    n: u64,
    afmt: &ActionFormatter<'_, F>,
) -> Result<(), anyhow::Error> {
    let result = sign_and_push(
        &args.node_args.api,
        client,
        &args.sig_args,
        actions,
        args.tx_args.trace,
        args.tx_args.console,
        Some(&progress),
        afmt,
    )
    .await;
    if let Err(err) = result {
        progress.suspend(|| {
            eprintln!("=====\n{:?}", err);
            eprintln!("-----\nThese files were in this failed transaction:");
            for f in files {
                eprintln!("    {}", f);
            }
        });
        return Err(err);
    } else {
        progress.inc(n);
    }
    Ok(())
}

fn find_psitest() -> OsString {
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(exe) = exe.canonicalize() {
            if let Some(parent) = exe.parent() {
                let psitest = format!("psitest{}", std::env::consts::EXE_SUFFIX);
                let sibling = parent.join(&psitest);
                if sibling.is_file() {
                    return sibling.into();
                }
                if parent.ends_with("rust/release") {
                    let in_build_dir = parent.parent().unwrap().parent().unwrap().join(psitest);
                    if in_build_dir.exists() {
                        return in_build_dir.into();
                    }
                }
            }
        }
    }
    "psitest".to_string().into()
}

/// The signer module of a key type for a KEY FILE: the one that ships with
/// these tools (`share/psibase/signers/<verify service>/`), checked against
/// the vectors beside it before it is given the file's key
/// (gofractally/psibase#2554). Loaded once for each type.
fn shipped_signer_module(
    verifier: AccountNumber,
) -> Result<Arc<psibase::SignerModule>, anyhow::Error> {
    static LOADED: std::sync::Mutex<Vec<(AccountNumber, Arc<psibase::SignerModule>)>> =
        std::sync::Mutex::new(Vec::new());
    let mut loaded = LOADED.lock().unwrap();
    if let Some((_, module)) = loaded.iter().find(|(name, _)| *name == verifier) {
        return Ok(module.clone());
    }
    let signer = Arc::new(
        psibase_signer::shipped(&data_directory()?, &verifier.to_string())
            .with_context(|| format!("the signer module of {verifier} that ships with psibase"))?,
    );
    let for_key = signer.clone();
    let module = Arc::new(psibase::SignerModule {
        public_key_of_secret: Box::new(move |secret| Ok(for_key.public_key_of_secret(secret)?)),
        sign_with_secret: Box::new(move |secret, id| Ok(signer.sign_with_secret(secret, id)?)),
    });
    loaded.push((verifier, module.clone()));
    Ok(module)
}

fn data_directory() -> Result<PathBuf, anyhow::Error> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let Some(parent) = exe.parent() else {
        return Err(anyhow!("Parent not found"));
    };
    let base = if parent.ends_with("bin") {
        parent.parent().unwrap()
    } else if parent.ends_with("rust/release") {
        parent.parent().unwrap().parent().unwrap()
    } else {
        parent
    };
    Ok(base.join("share/psibase"))
}

async fn add_package_registry(
    base_url: &reqwest::Url,
    account: Option<AccountNumber>,
    sources: &Vec<String>,
    mut client: reqwest::Client,
    result: &mut JointRegistry<BufReader<File>>,
) -> Result<(), anyhow::Error> {
    let chain_sources = if let Some(account) = account {
        handle_unbooted(get_package_sources(base_url, &mut client, account).await)?
    } else {
        Vec::new()
    };
    if sources.is_empty() && chain_sources.is_empty() {
        result.push(DirectoryRegistry::new(data_directory()?.join("packages")))?;
    } else {
        for source in sources {
            if source.starts_with("http:") || source.starts_with("https:") {
                result.push(HTTPRegistry::new(Url::parse(source)?, client.clone()).await?)?;
            } else if let Ok(owner) = AccountNumber::from_exact(&*source) {
                result.push(HTTPRegistry::with_account(base_url, owner, client.clone()).await?)?;
            } else {
                result.push(DirectoryRegistry::new(source.into()))?;
            }
        }
        for source in chain_sources {
            result.push(HTTPRegistry::with_source(base_url, source, client.clone()).await?)?;
        }
    }
    Ok(())
}

async fn get_package_registry(
    base_url: &reqwest::Url,
    account: Option<AccountNumber>,
    sources: &Vec<String>,
    client: reqwest::Client,
) -> Result<JointRegistry<BufReader<File>>, anyhow::Error> {
    let mut result = JointRegistry::new();
    add_package_registry(base_url, account, sources, client, &mut result).await?;
    Ok(result)
}

async fn boot(args: &BootArgs) -> Result<(), anyhow::Error> {
    if args.account_key.is_none() && args.producer_account_key.is_none() {
        eprintln!(
            "Note: booting without -k: the producer's account {} is on auth-any, so what is the producers' (root, the services' accounts) is taken from anybody{}. This is a chain for tests.",
            args.producer,
            if args.block_key.is_some() {
                "; the block key signs blocks and does not change that"
            } else {
                ""
            }
        );
    }
    let client = build_client(&args.node_args).await?;
    let mut package_registry = JointRegistry::new();
    let package_names = if args.services.is_empty() {
        vec!["DevDefault".to_string()]
    } else {
        let (files, packages) = FileSetRegistry::from_files(&args.services)?;
        package_registry.push(files)?;
        packages
    };
    add_package_registry(
        &args.node_args.api,
        None,
        &args.package_source,
        client.clone(),
        &mut package_registry,
    )
    .await?;
    let essential = EssentialServices::with_key(&args.block_key);
    let mut packages = package_registry
        .resolve(&package_names, false, &essential)
        .await?;
    let producer_account = match &args.producer_account_key {
        Some(key) => psibase::ProducerAccount::HeldByNode(key),
        None => psibase::ProducerAccount::of_key(&args.account_key),
    };
    let deadline = Utc::now() + Duration::seconds(i64::from(args.boot_timeout));
    let expiration = TimePointSec::from_chrono_floor(deadline).unwrap();
    let (boot_transactions, groups) = psibase::create_boot_transactions_as(
        &args.block_key,
        producer_account,
        args.producer,
        true,
        expiration,
        &mut packages,
        &essential,
        args.compression_level,
    )?;

    let schemas = get_schemas(&packages);
    let mut afmt = ActionFormatter::with_schemas(schemas, NullSchemaFetcher);

    let num_transactions: usize = groups.iter().map(|group| group.1.len()).sum();
    let progress = ProgressBar::new((num_transactions + boot_transactions.len()) as u64)
        .with_style(ProgressStyle::with_template(
            "{wide_bar} {pos}/{len}\n{msg}",
        )?);

    progress.set_message("Initializing chain");
    push_boot(
        args,
        &client,
        psio::to_pssz(&boot_transactions),
        &progress,
        &mut afmt,
    )
    .await?;
    progress.inc(boot_transactions.len() as u64);
    for (label, transactions, _) in groups {
        progress.set_message(label);
        for trx in transactions {
            push_transaction_optimistic(
                &args.node_args.api,
                client.clone(),
                psio::to_pssz(&trx),
                args.tx_args.trace,
                args.tx_args.console,
                Some(&progress),
                &afmt,
            )
            .await?;
            progress.inc(1)
        }
    }

    progress.finish_with_message(format!("Successfully booted {}", args.node_args.api));
    Ok(())
}

async fn push_boot(
    args: &BootArgs,
    client: &reqwest::Client,
    packed: Vec<u8>,
    progress: &ProgressBar,
    afmt: &mut ActionFormatter<'_, NullSchemaFetcher>,
) -> Result<(), anyhow::Error> {
    let trace: TransactionTrace = as_json(
        client
            .post(
                account!("x-admin")
                    .url(&args.node_args.api)?
                    .join("native/admin/push_boot")?,
            )
            .body(packed),
    )
    .await?;
    if args.tx_args.console {
        progress.suspend(|| print!("{}", trace.console()));
    }
    args.tx_args
        .trace
        .error_for_trace(trace, Some(progress), afmt)
        .await
        .context("Failed to boot")
}

fn normalize_upload_path(path: &Option<String>) -> String {
    let mut result = String::new();
    if let Some(s) = path {
        if !s.starts_with('/') {
            result.push('/');
        }
        result.push_str(s);
        while result.ends_with('/') {
            result.pop();
        }
    }
    result
}

async fn upload_tree(args: &UploadArgs) -> Result<(), anyhow::Error> {
    let client = build_client(&args.node_args).await?;
    let normalized_dest = normalize_upload_path(&args.dest);

    let mut actions = Vec::new();
    fill_tree(
        args.sender.into(),
        &mut actions,
        &normalized_dest,
        &args.source,
        true,
        args.compression_level,
    )?;

    let afmt = ActionFormatter::new(HttpSchemaFetcher {
        client: &client,
        base_url: &args.node_args.api,
    });

    let mut running = Vec::new();
    let progress = ProgressBar::new(actions.len() as u64).with_style(ProgressStyle::with_template(
        "{wide_bar} {pos}/{len} files",
    )?);

    while !actions.is_empty() {
        let mut n = 0;
        let mut size = 0;
        while n < actions.len() && n < 10 && size < 64 * 1024 {
            size += actions[n].1.rawData.len();
            n += 1;
        }

        let (selected_files, selected_actions) = actions.drain(..n).unzip();

        running.push(monitor_trx(
            args,
            &client,
            selected_files,
            proposed(selected_actions, &args.sig_args.proposer, true),
            progress.clone(),
            n as u64,
            &afmt,
        ));
    }

    let num_trx = running.len();
    let num_failed = join_all(running)
        .await
        .iter()
        .filter(|x| x.is_err())
        .count();
    if num_failed > 0 {
        progress.abandon();
        return Err(anyhow!("{}/{} failed transactions", num_failed, num_trx));
    }

    finish_progress(&args.sig_args, progress, num_trx);
    Ok(())
}

async fn push_transactions_parallel<'a, F: SchemaFetcher + 'a>(
    base_url: &'a Url,
    client: &'a reqwest::Client,
    sig_args: &'a SigArgs,
    transaction_groups: Vec<(String, Vec<Vec<Action>>, bool)>,
    fmt: TraceFormat,
    console: bool,
    progress: &ProgressBar,
    max_simultaneous_transactions: usize,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    struct GroupCount {
        n: u64,
        remaining: usize,
    }
    impl GroupCount {
        fn incref(&mut self) {
            self.remaining += 1
        }
        fn decref(&mut self, progress: &ProgressBar) {
            self.remaining -= 1;
            if self.remaining == 0 {
                progress.inc(self.n)
            }
        }
    }
    let mut futures = Vec::new();
    let mut current_group: Option<Rc<RefCell<GroupCount>>> = None;
    for (label, transactions, carry) in transaction_groups {
        if !carry {
            current_group = None;
        }
        if transactions.is_empty() {
            if current_group.is_none() {
                current_group = Some(Rc::new(RefCell::new(GroupCount { n: 0, remaining: 0 })))
            }
        } else {
            let mut prev_group = std::mem::replace(
                &mut current_group,
                Some(Rc::new(RefCell::new(GroupCount { n: 0, remaining: 0 }))),
            );
            for trx in transactions {
                let label = label.clone();
                let prev = std::mem::take(&mut prev_group);
                let current_group = current_group.as_ref().unwrap().clone();
                if let Some(prev) = &prev {
                    prev.borrow_mut().incref();
                }
                current_group.borrow_mut().incref();
                futures.push(async move {
                    progress.set_message(label.clone());
                    sign_and_push(
                        base_url,
                        client,
                        sig_args,
                        proposed(trx, &sig_args.proposer, true),
                        fmt,
                        console,
                        Some(progress),
                        afmt,
                    )
                    .await
                    .with_context(|| label.to_string())?;
                    if let Some(prev) = prev {
                        prev.borrow_mut().decref(progress);
                    }
                    current_group.borrow_mut().decref(progress);
                    Ok::<(), anyhow::Error>(())
                });
            }
        }
        current_group.as_ref().unwrap().borrow_mut().n += 1;
    }
    let mut available_slots = max_simultaneous_transactions;
    let mut running = FuturesUnordered::new();
    for future in futures {
        if available_slots == 0 {
            if let Some(res) = running.next().await {
                res?
            }
        } else {
            available_slots -= 1;
        }
        running.push(future)
    }
    while let Some(res) = running.next().await {
        res?
    }
    Ok(())
}

// ---- an account's files, and an app folder (gofractally/psibase#2482) ----

/// The files of a directory, as (path within it, bytes): `/psibase.json`,
/// `/site/index.html`. Hidden names are left out and links are not
/// followed, as the Files app's own uploader does.
fn read_folder(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, anyhow::Error> {
    fn walk(
        dir: &Path,
        prefix: &str,
        out: &mut Vec<(String, Vec<u8>)>,
    ) -> Result<(), anyhow::Error> {
        let mut entries: Vec<_> = read_dir(dir)
            .with_context(|| format!("Can not read {}", dir.display()))?
            .collect::<Result<_, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                return Err(anyhow!(
                    "{}: a name that is not text",
                    entry.path().display()
                ));
            };
            let kind = entry.file_type()?;
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let path = format!("{prefix}/{name}");
            if kind.is_dir() {
                walk(&entry.path(), &path, out)?;
            } else if kind.is_file() {
                out.push((
                    path,
                    std::fs::read(entry.path())
                        .with_context(|| format!("Can not read {}", entry.path().display()))?,
                ));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out)?;
    Ok(out)
}

/// An app folder of this computer, as it is (or will be) in the account's files.
struct LocalFolder {
    /// Where it is in the account's files: `/forum-1`.
    path: String,
    manifest: Option<psibase::app_folder::AppManifest>,
    plan: psibase::SitePlan,
    files: Vec<(String, Vec<u8>)>,
}

fn local_folder(args: &FilesArgs) -> Result<LocalFolder, anyhow::Error> {
    let Some(given) = &args.dir else {
        return Err(anyhow!("say which directory of this computer"));
    };
    let dir = given
        .canonicalize()
        .with_context(|| format!("Can not read {}", given.display()))?;
    let path = match &args.to {
        Some(to) => format!("/{}", to.trim_matches('/')),
        None => format!(
            "/{}",
            dir.file_name()
                .and_then(OsStr::to_str)
                .ok_or_else(|| anyhow!("{} has no name: say --to", dir.display()))?
        ),
    };
    if path == "/" {
        return Err(anyhow!(
            "--to names a folder of the account's files (/my-app), not the top one"
        ));
    }
    let files = read_folder(&dir)?;
    let objective: Vec<String> = args
        .objective
        .iter()
        .map(|name| format!("/{}", name.trim_start_matches('/')))
        .collect();
    let psibase::app_deploy::LocalApp { manifest, plan } =
        psibase::app_deploy::read_folder(args.sender.number(), files.clone(), &objective)
            .with_context(|| format!("{} cannot be stored as it is", dir.display()))?;
    Ok(LocalFolder {
        path,
        manifest,
        plan,
        files,
    })
}

/// The id of the folder at `path` of an account's files; None: there is none.
async fn folder_at(
    base_url: &Url,
    client: &mut reqwest::Client,
    account: AccountNumber,
    path: &str,
) -> Result<Option<String>, anyhow::Error> {
    #[derive(Deserialize)]
    struct Resolved {
        kind: String,
        handle: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        resolve: Option<Resolved>,
    }
    let answer: Answer = psibase::gql_query(
        base_url,
        client,
        account!("ipfs"),
        format!(
            "query {{ resolve(account: \"{account}\", folder: \"\", path: {}) {{ kind handle }} }}",
            serde_json::to_string(path)?
        ),
    )
    .await
    .with_context(|| "Cannot ask Files (ipfs) what is at that path")?;
    Ok(answer
        .resolve
        .filter(|found| found.kind == "folder")
        .map(|found| found.handle))
}

/// The hash of the code an account runs; None: it has none.
async fn code_running(
    base_url: &Url,
    client: &mut reqwest::Client,
    account: AccountNumber,
) -> Result<Option<[u8; 32]>, anyhow::Error> {
    #[derive(Deserialize)]
    #[allow(non_snake_case)]
    struct Code {
        codeHash: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        code: Option<Code>,
    }
    let answer: Answer = psibase::gql_query(
        base_url,
        client,
        account!("setcode"),
        format!("query {{ code(account: \"{account}\") {{ codeHash }} }}"),
    )
    .await
    .with_context(|| "Cannot ask setcode what code the account runs")?;
    let Some(code) = answer.code else {
        return Ok(None);
    };
    let hash =
        psibase::files_format::digest_of_hex(&code.codeHash.to_lowercase()).ok_or_else(|| {
            anyhow!(
                "setcode answered a code hash that is not one: {}",
                code.codeHash
            )
        })?;
    Ok((hash != [0u8; 32]).then_some(hash))
}

/// A failure of one of the account's transactions, said plainly where it
/// is one a newcomer meets: an account that was just made has no fuel.
fn plain_failure(account: AccountNumber, error: anyhow::Error) -> anyhow::Error {
    if format!("{error:#}").contains("insufficient resource balance") {
        return anyhow!(
            "{account} has no fuel: an account needs fuel before it can store files or set code, and this one has none (or not enough). Give {account} fuel, then run this command again. (The network said: \"{account} has insufficient resource balance\".)"
        );
    }
    error
}

async fn send_actions(
    args: &FilesArgs,
    client: &reqwest::Client,
    actions: Vec<Action>,
) -> Result<(), anyhow::Error> {
    let afmt = ActionFormatter::new(HttpSchemaFetcher {
        client,
        base_url: &args.node_args.api,
    });
    let actions = proposed(actions, &args.sig_args.proposer, true);
    sign_and_push(
        &args.node_args.api,
        client,
        &args.sig_args,
        actions,
        args.tx_args.trace,
        args.tx_args.console,
        None,
        &afmt,
    )
    .await
    .map_err(|error| plain_failure(args.sender.number(), error))
}

/// The address of an account's app on the node addressed.
fn app_address(args_api: &Url, account: AccountName) -> String {
    account
        .url(args_api)
        .map(|url| url.to_string())
        .unwrap_or_else(|_| format!("the host {account}.<network>"))
}

async fn files_upload(args: &FilesArgs) -> Result<(), anyhow::Error> {
    if args.stored.is_some() {
        return Err(anyhow!(
            "--stored is for deploy: an upload is of a directory of this computer"
        ));
    }
    let mut client = build_client(&args.node_args).await?;
    let api = &args.node_args.api;
    let folder = local_folder(args)?;
    let plan = &folder.plan;
    let app_name = args.sender;
    let account = app_name.number();
    let tiers = psibase::files_tiers(api, &mut client, &plan.handles())
        .await
        .with_context(|| "Cannot ask Files (ipfs) what it has stored")?;
    let have = plan.stored_in_tier(&tiers);
    let size = plan.upload_size(&have);
    let shown = args
        .dir
        .as_ref()
        .map(|dir| dir.display().to_string())
        .unwrap_or_default();
    println!(
        "{shown}: {} files, {} bytes, folder id {}",
        plan.files, plan.bytes, plan.id
    );
    if let Some(manifest) = &folder.manifest {
        let code: Vec<String> = manifest
            .code_files()
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        println!("psibase.json: an app folder of {app_name}; code files, stored where a transaction can read them: {}", if code.is_empty() { "none".to_string() } else { code.join(", ") });
    }
    println!("to upload (nothing is sent yet): {} of {} chunks ({} of {} bytes), {} file trees, {} folders", size.chunks_sent, size.chunks, size.chunk_bytes_sent, size.chunk_bytes, size.nodes_sent, size.folders_sent);

    let at_path = folder_at(api, &mut client, account, &folder.path).await?;
    let upload =
        psibase::app_deploy::upload(plan, account, &have, &folder.path, at_path.as_deref());
    let (chunks_to_send, structure_to_send) = (
        upload.chunks.len(),
        upload.structure.iter().map(Vec::len).sum::<usize>(),
    );
    let (mut chunks_done, mut structure_done) = (0usize, 0usize);
    let outcome = upload_steps(
        args,
        &mut client,
        &folder,
        upload,
        &mut chunks_done,
        &mut structure_done,
    )
    .await;
    if let Err(error) = outcome {
        // What was printed above was the plan. Say what became of it, last.
        eprintln!();
        if chunks_done == 0 && structure_done == 0 {
            eprintln!("UPLOAD FAILED. Nothing was uploaded, and there is no folder {} in the files of {app_name}.", folder.path);
        } else {
            eprintln!(
                "UPLOAD FAILED. Stored before it failed: at least {chunks_done} of {chunks_to_send} transactions of chunks, and {structure_done} of {structure_to_send} file trees and folders. The folder was NOT put at {}: the files of {app_name} are as they were. Run the same command again: only what is missing is sent.",
                folder.path
            );
        }
        return Err(error);
    }
    Ok(())
}

/// The transactions of an upload, in order. `chunks_done` counts chunks,
/// `structure_done` file trees and folders, as their transactions succeed.
async fn upload_steps(
    args: &FilesArgs,
    client: &mut reqwest::Client,
    folder: &LocalFolder,
    upload: psibase::app_deploy::Upload,
    chunks_done: &mut usize,
    structure_done: &mut usize,
) -> Result<(), anyhow::Error> {
    let account = args.sender;
    let plan = &folder.plan;
    // (Said last: an upload below /site changes the folder kept there and
    // publishes nothing.)
    let not_published = upload.not_published(account.number());
    // Chunks: any order, each action (at most two chunks) a transaction of its own.
    for group in upload.chunks.chunks(4) {
        try_join_all(
            group
                .iter()
                .map(|action| send_actions(args, client, vec![action.clone()])),
        )
        .await?;
        *chunks_done += group.len();
    }
    // File trees and folders: in order, each naming what is stored before it.
    for batch in upload.structure {
        let n = batch.len();
        send_actions(args, client, batch).await?;
        *structure_done += n;
    }
    // The folder gets its name in the account's files and, where that
    // name is /site, is published as the account's pages: one transaction.
    let (names, publishes) = (upload.names, upload.publishes);
    if !upload.last.is_empty() {
        send_actions(args, client, upload.last).await?;
    }
    if names {
        println!(
            "Uploaded. {account}{} is now folder {}",
            folder.path, plan.id
        );
    } else if publishes {
        println!("{account}{} is this folder already", folder.path);
    } else {
        println!(
            "{account}{} is this folder already: nothing to do",
            folder.path
        );
    }
    if publishes {
        println!("Published. The code entry of {account}'s pages names this folder and the file store holds it: it is what the address of {account} serves");
    }
    if let Some(line) = not_published {
        println!("{line}");
    }
    Ok(())
}

/// The stored bytes of a file of the chain's file store, by its content id.
async fn stored_bytes(
    base_url: &Url,
    client: &reqwest::Client,
    handle: &str,
) -> Result<Vec<u8>, anyhow::Error> {
    let url = account!("ipfs")
        .url(base_url)?
        .join(&format!("/ipfs/{handle}"))?;
    let reply = client
        .get(url.clone())
        .send()
        .await
        .with_context(|| format!("Cannot fetch {url}"))?;
    if !reply.status().is_success() {
        return Err(anyhow!(
            "Files (ipfs) answered {} for {url}",
            reply.status()
        ));
    }
    Ok(reply.bytes().await?.to_vec())
}

/// What `path` names under `folder` of an account's files: "file" or
/// "folder", and its content id. None: nothing.
async fn stored_entry(
    base_url: &Url,
    client: &mut reqwest::Client,
    account: AccountNumber,
    folder: &str,
    path: &str,
) -> Result<Option<(String, String)>, anyhow::Error> {
    #[derive(Deserialize)]
    struct Resolved {
        kind: String,
        handle: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        resolve: Option<Resolved>,
    }
    let answer: Answer = psibase::gql_query(
        base_url,
        client,
        account!("ipfs"),
        format!(
            "query {{ resolve(account: \"{account}\", folder: {}, path: {}) {{ kind handle }} }}",
            serde_json::to_string(folder)?,
            serde_json::to_string(path)?
        ),
    )
    .await
    .with_context(|| "Cannot ask Files (ipfs) what is at that path")?;
    Ok(answer.resolve.map(|found| (found.kind, found.handle)))
}

use psibase::app_deploy::{profile_of, AppFolder};

/// The id of the folder the store shows `account` from now. None: the
/// store does not show it (it is not listed, its listing is no longer
/// true, or this chain has no store).
async fn listed_version(
    base_url: &Url,
    client: &mut reqwest::Client,
    account: AccountNumber,
) -> Option<String> {
    #[derive(Deserialize)]
    struct Card {
        version: String,
    }
    #[derive(Deserialize)]
    struct Page {
        card: Card,
    }
    #[derive(Deserialize)]
    struct Answer {
        app: Option<Page>,
    }
    let answer: Answer = psibase::gql_query(
        base_url,
        client,
        psibase::services::appstore::SERVICE,
        format!("query {{ app(account: \"{account}\") {{ card {{ version }} }} }}"),
    )
    .await
    .ok()?;
    answer.app.map(|page| page.card.version)
}

/// An app folder that is in the account's files already, read from the chain.
async fn stored_app_folder(
    args: &FilesArgs,
    client: &mut reqwest::Client,
    path: &str,
) -> Result<AppFolder, anyhow::Error> {
    use psibase::app_folder::{AppManifest, APP_MANIFEST};
    let api = &args.node_args.api;
    let app_name = args.sender;
    let account = app_name.number();
    let path = format!("/{}", path.trim_matches('/'));
    if path == "/" {
        return Err(anyhow!(
            "--stored names a folder of the account's files (/my-app), not the top one"
        ));
    }
    let Some(id) = folder_at(api, client, account, &path).await? else {
        return Err(anyhow!("there is no folder {path} in the files of {app_name} (psibase files ls -S {app_name} lists them)"));
    };
    let Some((kind, handle)) = stored_entry(api, client, account, &path, APP_MANIFEST).await?
    else {
        return Err(anyhow!(
            "the folder {path} of {app_name}'s files has no {APP_MANIFEST}: it is not an app folder"
        ));
    };
    if kind != "file" {
        return Err(anyhow!("{path}/{APP_MANIFEST} is not a file"));
    }
    let text = stored_bytes(api, client, &handle).await?;
    let manifest = AppManifest::parse(
        std::str::from_utf8(&text).map_err(|_| anyhow!("{APP_MANIFEST} is not text"))?,
    )?;
    manifest.check_account(account)?;
    let mut code = Vec::new();
    for (sub, name) in manifest.code_files() {
        let Some((kind, handle)) = stored_entry(api, client, account, &path, &name).await? else {
            return Err(anyhow!(
                "{APP_MANIFEST} names the code file {name}, and the folder {path} has none"
            ));
        };
        if kind != "file" {
            return Err(anyhow!("{path}/{name} is not a file"));
        }
        let schema = psibase::app_folder::schema_file(&name);
        if stored_entry(api, client, account, &path, &schema)
            .await?
            .is_none()
        {
            return Err(anyhow!("the code file {name} has no schema beside it: the folder {path} must hold {schema}, extracted from that wasm when it was built"));
        }
        // (Raw .wasm: the hash setCode records is the hash of the file's bytes. Compressed code, #2480, changes this line.)
        let hash: [u8; 32] = Sha256::digest(stored_bytes(api, client, &handle).await?).into();
        code.push((sub, name, hash));
    }
    let node_local = stored_entry(
        api,
        client,
        account,
        &path,
        psibase::app_folder::NODE_LOCAL_FILE,
    )
    .await?
    .is_some();
    let terms = stored_entry(
        api,
        client,
        account,
        &path,
        psibase::files_format::APP_TERMS,
    )
    .await?
    .is_some();
    let profile = match stored_entry(
        api,
        client,
        account,
        &path,
        psibase::app_profile::APP_PROFILE,
    )
    .await?
    {
        Some((kind, handle)) if kind == "file" => {
            Some(profile_of(&stored_bytes(api, client, &handle).await?))
        }
        Some(_) => Some(Err(format!(
            "{} is not a file",
            psibase::app_profile::APP_PROFILE
        ))),
        None => None,
    };
    Ok(AppFolder {
        path,
        id,
        manifest,
        code,
        node_local,
        terms,
        profile,
    })
}

/// An app folder of this computer, which must be in the account's files as it is here.
async fn local_app_folder(
    args: &FilesArgs,
    client: &mut reqwest::Client,
) -> Result<AppFolder, anyhow::Error> {
    use psibase::app_folder::APP_MANIFEST;
    let api = &args.node_args.api;
    let app_name = args.sender;
    let account = app_name.number();
    let folder = local_folder(args)?;
    let shown = args
        .dir
        .as_ref()
        .map(|dir| dir.display().to_string())
        .unwrap_or_default();
    let Some(manifest) = folder.manifest.clone() else {
        return Err(anyhow!(
            "{shown} has no {APP_MANIFEST}: it is not an app folder"
        ));
    };
    let id = folder.plan.id.to_string();
    match folder_at(api, client, account, &folder.path).await? {
        Some(stored) if stored == id => {}
        Some(stored) => {
            return Err(anyhow!(
                "NOT DEPLOYED. {app_name}{} is folder {stored}, and {shown} is folder {id}: they are not the same files. Upload this directory first (psibase files upload), or deploy what is stored (psibase files deploy --stored {})",
                folder.path,
                folder.path
            ));
        }
        None => {
            return Err(anyhow!(
                "NOT DEPLOYED. There is no folder {} in the files of {app_name}: an upload puts it there as its last step, so it was not run or did not finish. Run psibase files upload, and deploy when it says \"Uploaded\"",
                folder.path
            ));
        }
    }
    AppFolder::of_files(&folder.path, &id, manifest, &folder.files)
}

async fn files_deploy(args: &FilesArgs) -> Result<(), anyhow::Error> {
    use psibase::app_folder::{code_account, CodeState, APP_MANIFEST};
    let mut client = build_client(&args.node_args).await?;
    let api = &args.node_args.api;
    let app_name = args.sender;
    let account = app_name.number();
    let folder = match &args.stored {
        Some(path) => stored_app_folder(args, &mut client, path).await?,
        None => local_app_folder(args, &mut client).await?,
    };
    let manifest = &folder.manifest;
    let id = folder.id.clone();
    let mut code = Vec::new();
    for (sub, name, hash) in folder.code.iter().cloned() {
        let runs = code_running(api, &mut client, code_account(account, sub)).await?;
        code.push(CodeState {
            sub,
            name,
            hash,
            runs,
        });
    }
    let site_before = folder_at(api, &mut client, account, "/site").await?;

    let listed = listed_version(api, &mut client, account).await;
    // (the one transaction, and what it does about the app's place in the
    // store: psibase::app_deploy, which every client of a deploy shares)
    let deploy = psibase::app_deploy::deploy(
        account,
        &folder,
        &code,
        site_before.as_deref(),
        listed.as_deref(),
    )?;
    let actions = deploy.actions.clone();
    if let Err(error) = send_actions(args, &client, actions).await {
        eprintln!(
            "NOT DEPLOYED. Nothing changed: the code and the site of {app_name} are as they were."
        );
        return Err(error);
    }

    println!(
        "{app_name} deployed from {app_name}{} (folder {id}), in one transaction",
        folder.path
    );
    for file in &code {
        let target = code_account(account, file.sub);
        if file.changed() {
            println!(
                "  code   {target}: set from {} ({})",
                file.name,
                psibase::files_format::hex(&file.hash)
            );
        } else {
            println!("  code   {target}: unchanged, skipped ({})", file.name);
        }
    }
    if !deploy.site_changes {
        println!("  site   unchanged, skipped (this folder is the account's site already)");
    } else {
        println!("  site   {app_name}/site is now this folder: its pages are under site/, the rest is served from its own place");
    }
    println!("  pages  published: the code entry of {app_name}'s pages names this folder and the file store holds it");
    {
        use psibase::app_deploy::StoreOutcome;
        // What the store shows is asked again after the deploy (a
        // roll-back to the folder the store's row names makes that row
        // true again), only where that can change what is said.
        let listed_after = match deploy.relist {
            psibase::app_deploy::Relist::No if listed.is_none() => {
                listed_version(api, &mut client, account).await.is_some()
            }
            _ => listed.is_some(),
        };
        let outcome = deploy.store_outcome(
            listed.is_some(),
            listed_after,
            matches!(folder.profile, Some(Ok(_))),
        );
        match &outcome {
            None => {}
            Some(StoreOutcome::NotListed) => println!(
                "  store  {}. To list this release: psibase files list{}",
                StoreOutcome::NotListed.said(account),
                match &args.dir {
                    Some(dir) => format!(" {}", dir.display()),
                    None => " <the release's directory>".to_string(),
                }
            ),
            Some(left @ StoreOutcome::Left(_)) => println!(
                "  STORE  {}. Add one and list it again (psibase files list)",
                left.said(account)
            ),
            Some(other) => println!("  store  {}", other.said(account)),
        }
    }
    if let Some(validator) = code
        .iter()
        .find(|file| file.sub == psibase::app_folder::VALIDATOR_SUB)
    {
        println!(
            "  note   {} is now the code of {}. It is not a validator yet: a claim is checked only by a service that has the verify flag, which only the network's own authority can set (setcode.setFlags), and no deploy does",
            validator.name,
            code_account(account, psibase::app_folder::VALIDATOR_SUB)
        );
    }
    if !folder.terms {
        println!("  note   the folder has no {}: an app is to carry its terms of service there (not required yet)", psibase::files_format::APP_TERMS);
    }
    if folder.node_local {
        println!("  note   {} is in the folder and was not installed: it runs on a node, and a node's operator installs it", psibase::app_folder::NODE_LOCAL_FILE);
    }
    println!("  at     {}", app_address(api, app_name));
    println!("         (a node that asks who is asking answers 401 to a fetch with no session: open it in a browser and sign in)");
    if !manifest.dependencies.is_empty() {
        println!(
            "  note   {} dependencies are listed in {APP_MANIFEST}; nothing checks them yet",
            manifest.dependencies.len()
        );
    }
    Ok(())
}

async fn files_list(args: &FilesArgs) -> Result<(), anyhow::Error> {
    use psibase::app_profile::{AppProfile, APP_PROFILE};
    use psibase::services::appstore;
    let mut client = build_client(&args.node_args).await?;
    let api = &args.node_args.api;
    let folder = local_folder(args)?;
    let app_name = args.sender;
    let account = app_name.number();
    let dir = args
        .dir
        .as_deref()
        .map(|dir| dir.display().to_string())
        .unwrap_or_default();
    let Some((_, bytes)) = folder
        .files
        .iter()
        .find(|(name, _)| name.strip_prefix('/') == Some(APP_PROFILE))
    else {
        return Err(anyhow!(
            "{} has no {APP_PROFILE}: the app's name, summary and category, as the store lists it",
            dir
        ));
    };
    let profile = AppProfile::parse(
        std::str::from_utf8(bytes).map_err(|_| anyhow!("{APP_PROFILE} is not text"))?,
    )?;
    let id = folder.plan.id.to_string();
    // An app folder is listed as what is deployed: the account's site,
    // which a deploy makes this very folder. A directory with no manifest
    // holds a listing only (an app installed as a package), and is listed
    // from where it was uploaded.
    let listed = if folder.manifest.is_some() {
        match folder_at(api, &mut client, account, "/site").await? {
            Some(site) if site == id => "/site".to_string(),
            _ => return Err(anyhow!("{} is not what {app_name} has deployed (folder {id}): deploy it first (psibase files deploy)", dir)),
        }
    } else {
        match folder_at(api, &mut client, account, &folder.path).await? {
            Some(stored) if stored == id => folder.path.clone(),
            _ => return Err(anyhow!("{app_name}{} is not this directory (folder {id}): upload it first (psibase files upload)", folder.path)),
        }
    };
    let action = appstore::Wrapper::pack_from(account).list(
        listed.clone(),
        profile.name.clone(),
        profile.summary.clone(),
        profile.category.clone(),
    );
    send_actions(args, &client, vec![action]).await?;
    println!(
        "{}: {app_name} is listed in the app store from {app_name}{listed} ({})",
        profile.name, profile.category
    );
    Ok(())
}

async fn files_ls(args: &FilesLsArgs) -> Result<(), anyhow::Error> {
    use psibase::app_folder::APP_MANIFEST;
    #[derive(Deserialize)]
    struct Entry {
        name: String,
        kind: String,
        size: u64,
        handle: String,
    }
    #[derive(Deserialize)]
    #[allow(non_snake_case)]
    struct Page {
        id: String,
        count: u32,
        entries: Vec<Entry>,
        hasNextPage: bool,
        endCursor: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        folder: Option<Page>,
    }
    let mut client = build_client(&args.node_args).await?;
    let api = &args.node_args.api;
    let account = args.sender;
    let path = format!("/{}", args.path.as_deref().unwrap_or("").trim_matches('/'));
    // The folder kept at /site: the path, not what is published.
    let kept_at_site = folder_at(api, &mut client, account, "/site").await?;
    let mut after = String::new();
    let mut first = true;
    loop {
        let answer: Answer = psibase::gql_query(
            api,
            &mut client,
            account!("ipfs"),
            format!(
                "query {{ folder(account: \"{account}\", path: {}, first: 100, after: {}) {{ id count entries {{ name kind size handle }} hasNextPage endCursor }} }}",
                serde_json::to_string(&path)?,
                serde_json::to_string(&after)?
            ),
        )
        .await
        .with_context(|| "Cannot ask Files (ipfs) for that folder")?;
        let Some(page) = answer.folder else {
            return Err(anyhow!(
                "there is no folder {path} in the files of {account}"
            ));
        };
        if first {
            println!(
                "{account}{path}: {} entries, folder id {}",
                page.count, page.id
            );
            first = false;
        }
        for entry in &page.entries {
            let mut notes = Vec::new();
            if entry.kind == "folder" {
                let inside = format!("{}/{}", path.trim_end_matches('/'), entry.name);
                if let Some((kind, _)) =
                    stored_entry(api, &mut client, account, &inside, APP_MANIFEST).await?
                {
                    if kind == "file" {
                        notes = psibase::app_deploy::app_folder_notes(
                            &inside,
                            &entry.handle,
                            kept_at_site.as_deref(),
                        );
                    }
                }
            }
            let notes = if notes.is_empty() {
                String::new()
            } else {
                format!("  ({})", notes.join("; "))
            };
            println!(
                "  {:<6} {:>12}  {}  {}{}{notes}",
                entry.kind,
                entry.size,
                entry.handle,
                entry.name,
                if entry.kind == "folder" { "/" } else { "" }
            );
        }
        if !page.hasNextPage {
            break;
        }
        after = page.endCursor;
    }
    Ok(())
}

/// `psibase files id`: the handle of each file, read a chunk at a time.
fn files_id(args: &FilesIdArgs) -> Result<(), anyhow::Error> {
    for path in &args.files {
        let mut f = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        let handle = psibase::package_handle_of(&mut f)
            .with_context(|| format!("Cannot read {}", path.display()))?;
        println!("{}  {}", handle, path.display());
    }
    Ok(())
}

async fn publish(args: &PublishArgs) -> Result<(), anyhow::Error> {
    let mut client = build_client(&args.node_args).await?;

    // Read package metadata and determine which packages are already published
    let mut query_existing = "query {".to_string();

    let mut all_meta = Vec::new();

    for (i, path) in args.packages.iter().enumerate() {
        let f = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        let package = PackagedService::new(BufReader::new(f))?;
        let meta = package.meta();
        use std::fmt::Write;
        write!(
            &mut query_existing,
            " p{}: package(owner: {}, name: {}, version: {}) {{ handle }}",
            i,
            serde_json::to_string(&args.sender)?,
            serde_json::to_string(&meta.name)?,
            serde_json::to_string(&meta.version)?
        )?;
        all_meta.push(meta.clone());
    }

    query_existing += " }";

    // A query without a field is not a GraphQL document.
    let existing = if all_meta.is_empty() {
        serde_json::Value::Object(Default::default())
    } else {
        psibase::gql_query::<serde_json::Value>(
            &args.node_args.api,
            &mut client,
            packages::SERVICE,
            query_existing,
        )
        .await?
    };
    let existing = existing.as_object().unwrap();
    let num_new = existing.values().filter(|p| p.is_null()).count();

    let progress = ProgressBar::new(num_new as u64).with_style(ProgressStyle::with_template(
        "{wide_bar} {pos}/{len}\n{msg}",
    )?);
    progress.set_message("Preparing transactions");

    let action_limit: usize = 1024 * 1024;
    let mut builder = TransactionBuilder::new(
        action_limit,
        |actions: Vec<Action>| -> Result<Vec<Action>, anyhow::Error> { Ok(actions) },
    );

    for (i, path) in args.packages.iter().enumerate() {
        let mut f = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        // Read the file
        let mut content = Vec::new();
        f.read_to_end(&mut content)?;
        // The handle of the package file: what names it on the chain
        let handle = psibase::package_handle(&content).to_bytes();
        let existing_info = &existing[&format!("p{}", i)];
        let meta = &all_meta[i];
        if existing_info.is_null() {
            let dest = format!("/packages/{}-{}.psi", &meta.name, &meta.version);
            builder.set_label(format!("Publishing {}-{}", &meta.name, &meta.version));
            builder.push(vec![
                sites::Wrapper::pack_from(args.sender.into()).storeSys(
                    dest.clone().into(),
                    "application/zip".to_string(),
                    None,
                    content.into(),
                ),
                packages::Wrapper::pack_from(args.sender.into()).publish(
                    meta.clone(),
                    handle,
                    dest,
                ),
            ])?;
            progress.inc(1);
        } else if existing_info["handle"]
            .as_str()
            .and_then(|text| psio::from_hex_array::<36>(text).ok())
            != Some(handle)
        {
            progress.suspend(|| {
                eprintln!(
                    "{}-{} has already been published",
                    &meta.name, &meta.version
                );
            })
        }
    }
    progress.reset();

    let transactions = builder.finish()?;
    let num_transactions: usize = transactions.iter().map(|group| group.1.len()).sum();

    progress.set_message("Publishing packages");

    let afmt = ActionFormatter::new(HttpSchemaFetcher {
        client: &client,
        base_url: &args.node_args.api,
    });

    let result: Result<_, anyhow::Error> = push_transactions_parallel(
        &args.node_args.api,
        &client,
        &args.sig_args,
        transactions,
        args.tx_args.trace,
        args.tx_args.console,
        &progress,
        4,
        &afmt,
    )
    .await;
    if result.is_ok() {
        progress.finish_and_clear();
    } else {
        progress.abandon();
    }
    result?;

    finish_progress(&args.sig_args, progress, num_transactions);
    Ok(())
}

/// For a package that keeps a site in Files: asks the chain which of the
/// site's chunks, file trees and folders it has, so that only the rest is
/// uploaded, and says what that comes to.
async fn ask_stored<T: Read + Seek>(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    package: &mut PackagedService<T>,
    files_installed: bool,
    files_serve_apps: bool,
    sites_installed: bool,
    old: Option<&psibase::PackageManifest>,
) -> Result<(), anyhow::Error> {
    if !package.has_site() {
        return Ok(());
    }
    // THE ORDER OF AN UPGRADE, refused here rather than written in a note.
    // A site in Files is served for an account that has a server of its
    // own (every plugin, the shared library under /common/) only by the
    // http service and file store that know that rule: the file store's
    // query service then has the action `serveSiteFiles`. Installing such
    // a package on a chain that lacks it takes the files out of `sites`
    // and leaves them unserved: /common/* would answer 404 on every host.
    // The http service and the file store are never refused themselves.
    if files_installed && !files_serve_apps && !["Ipfs", "HttpServer"].contains(&package.name()) {
        return Err(anyhow!(
            "The package {} keeps its site in Files, and the file store on this chain is older than that: it does not serve an account's site files beside the account's own server (its query service has no action serveSiteFiles). Nothing was changed. First install the http service and the file store, BOTH, in a run of their own (never the file store alone: the http service is the one that asks it), then run this again:\n    psibase install --reinstall HttpServer Ipfs",
            package.name()
        ));
    }
    if !files_installed {
        return Err(anyhow!(
            "The package {} keeps its site in Files (site-store = \"files\"), and Files is not installed on this chain. Install it first: psibase install Ipfs",
            package.name()
        ));
    }
    // One store per account, asked of the chain: what `sites` still has
    // for an account of this site after this install wins over Files.
    if sites_installed {
        let mut accounts: Vec<AccountNumber> = package
            .manifest()
            .files
            .unwrap_or_default()
            .iter()
            .map(|file| file.account)
            .collect();
        accounts.sort();
        accounts.dedup();
        for account in accounts {
            psibase::refuse_site_in_both(base_url, client, package.name(), account, old).await?;
        }
    }
    let plans = package.site_plans()?;
    let handles: Vec<_> = plans.iter().flat_map(|plan| plan.handles()).collect();
    let stored = psibase::files_stored(base_url, client, &handles)
        .await
        .with_context(|| "Cannot ask Files (ipfs) what it has stored")?;
    for plan in &plans {
        let size = plan.upload_size(&stored);
        eprintln!(
            "{}: the site of {} is {} files ({} stored compressed), {} bytes stored in {} chunks ({}); to upload: {} chunks, {} bytes",
            package.name(),
            plan.account,
            plan.files,
            plan.compressed,
            plan.bytes,
            size.chunks,
            plan.id,
            size.chunks_sent,
            size.chunk_bytes_sent,
        );
    }
    package.set_stored(stored);
    Ok(())
}

async fn apply_packages<
    R: PackageRegistry,
    F: Fn(Vec<Action>) -> Result<Vec<Action>, anyhow::Error>,
    G: Fn(Vec<Action>) -> Result<Vec<Action>, anyhow::Error>,
    H: Fn(Vec<Action>) -> Result<Vec<Action>, anyhow::Error>,
>(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    reg: &R,
    ops: Vec<PackageOp>,
    mut uploader: StagedUpload,
    out: &mut TransactionBuilder<Vec<Action>, F>,
    files: &mut TransactionBuilder<Vec<Action>, G>,
    structure: &mut TransactionBuilder<Vec<Action>, H>,
    sender: AccountNumber,
    compression_level: u32,
    existing: PackageList,
) -> Result<SchemaMap, anyhow::Error> {
    structure.set_label("Making files and folders".to_string());
    let mut schemas = SchemaMap::new();
    let ops = fetch_packages(
        reg,
        ops,
        &existing,
        &HttpSchemaFetcher { client, base_url },
        &mut schemas,
        &EssentialServices::empty(),
    )
    .await?;
    // A site kept in Files is uploaded before the transaction that
    // installs its package, so the file store must be on the chain now.
    let files_installed = existing.contains_package("Ipfs");
    // Whether the file store ON THE CHAIN NOW serves an account's site
    // files beside the account's own server (ask_stored). Asked before
    // anything of this run is sent: a run that also replaces the file
    // store does not count.
    //
    // WHAT IS ASKED, AND ITS LIMIT. The file store's query service has
    // the action `serveSiteFiles` exactly from the release that serves
    // such sites: a real action, found in the schema the chain keeps.
    // The other half of the rule is in the http service, which makes
    // that call, and nothing on the chain says which http service is
    // installed: packages carry the tree's one version, and the http
    // service has no action that came with the rule. So a chain with the
    // new file store under an OLD http service passes here, and sites
    // moved onto it are not served until the http service is installed.
    // THE RULE that keeps a chain out of that state is the order of the
    // two runs, and it is said in the refusal: the http service and the
    // file store are installed TOGETHER, in a run of their own
    // (`psibase install --reinstall HttpServer Ipfs`; the http service
    // goes first in it, the file store depends on it), and never the file
    // store alone.
    //
    // A question that FAILS is reported as that, not as an old chain: the
    // advice for an old chain would not help.
    let files_serve_apps = if files_installed {
        HttpSchemaFetcher { client, base_url }
            .fetch_schema(psibase::services::r_ipfs::SERVICE)
            .await
            .with_context(|| {
                format!(
                    "Cannot ask the chain for the schema of the file store's query service ({}), which says whether a site kept in Files is served beside an account's own server. Nothing was changed",
                    psibase::services::r_ipfs::SERVICE
                )
            })?
            .actions
            .contains_key("serveSiteFiles")
    } else {
        false
    };
    let sites_installed = existing.contains_package("Sites");
    let updated_packages = existing.into_updated(&ops, sender);
    for op in ops {
        match op {
            PackageOpFull::Install(mut package) => {
                out.set_label(format!(
                    "Installing {}-{}",
                    package.name(),
                    package.version()
                ));
                files.set_label(format!(
                    "Uploading files for {}-{}",
                    package.name(),
                    package.version()
                ));
                ask_stored(
                    base_url,
                    client,
                    &mut package,
                    files_installed,
                    files_serve_apps,
                    sites_installed,
                    None,
                )
                .await?;
                out.push_all(psibase::package_actions(
                    &mut package,
                    None,
                    Some(&mut uploader),
                    sender,
                    compression_level,
                    &schemas,
                    &updated_packages,
                )?)?;
                files.push_all(std::mem::take(&mut uploader.actions))?;
                structure.push_all(std::mem::take(&mut uploader.structure))?;
            }
            PackageOpFull::Replace(meta, mut package) => {
                // TODO: skip unmodified files (?)
                out.set_label(format!(
                    "Updating {}-{} -> {}-{}",
                    &meta.name,
                    &meta.version,
                    package.name(),
                    package.version()
                ));
                files.set_label(format!(
                    "Uploading files for {}-{}",
                    package.name(),
                    package.version()
                ));
                let old_manifest =
                    get_installed_manifest(base_url, client, &meta.name, sender).await?;
                ask_stored(
                    base_url,
                    client,
                    &mut package,
                    files_installed,
                    files_serve_apps,
                    sites_installed,
                    Some(&old_manifest),
                )
                .await?;
                // A site that leaves `sites` with this upgrade leaves no
                // setting behind there (psibase::sites_settings_cleanup).
                let cleanup = psibase::sites_settings_cleanup(
                    base_url,
                    client,
                    &old_manifest,
                    &package.manifest(),
                )
                .await?;
                // What the old package had and the new one has not is
                // removed, and the new package installed
                let mut groups = psibase::package_actions(
                    &mut package,
                    Some((&old_manifest, &meta.name)),
                    Some(&mut uploader),
                    sender,
                    compression_level,
                    &schemas,
                    &updated_packages,
                )?;
                // In the transaction that removes the old files: the first.
                match groups.first_mut() {
                    Some(first) => first.splice(0..0, cleanup).for_each(drop),
                    None => groups.push(cleanup),
                }
                out.push_all(groups)?;
                files.push_all(std::mem::take(&mut uploader.actions))?;
                structure.push_all(std::mem::take(&mut uploader.structure))?;
            }
            PackageOpFull::Remove(meta) => {
                out.set_label(format!("Removing {}", &meta.name));
                let old_manifest =
                    get_installed_manifest(base_url, client, &meta.name, sender).await?;
                old_manifest.remove(&meta.name, out)?;
            }
        }
    }
    Ok(schemas)
}

async fn do_install<T: Read + Seek>(
    mut client: reqwest::Client,
    package_registry: JointRegistry<T>,
    to_install: Vec<PackageOp>,
    sender: AccountNumber,
    node_args: &NodeArgs,
    sig_args: &SigArgs,
    tx_args: &TxArgs,
    compression_level: u32,
    existing: PackageList,
) -> Result<(), anyhow::Error> {
    let mut id_bytes = <[u8; 8]>::default();
    getrandom::getrandom(&mut id_bytes)?;
    let id = u64::from_ne_bytes(id_bytes);

    let index_cell = Cell::new(0);

    let auto_exec_cell = Cell::new(false);

    // (The builders give each transaction's actions; a transaction is
    // signed when it is sent, against the head of that moment.)
    let build_transaction = |mut actions: Vec<Action>| -> Result<Vec<Action>, anyhow::Error> {
        let index = index_cell.get();
        index_cell.set(index + 1);
        let auto_exec = auto_exec_cell.get();
        actions.insert(
            0,
            packages::Wrapper::pack_from(sender).checkOrder(id.clone(), index),
        );
        Ok(proposed(actions, &sig_args.proposer, auto_exec))
    };

    let action_limit: usize = 1024 * 1024;

    let mut trx_builder = TransactionBuilder::new(action_limit, build_transaction);

    let uploader = StagedUpload::new(id.clone(), sig_args.proposer.map_or(sender, |s| s.into()));

    let mut upload_builder = TransactionBuilder::new(
        action_limit,
        |actions: Vec<Action>| -> Result<Vec<Action>, anyhow::Error> { Ok(actions) },
    );
    // The file trees and folders of sites kept in Files: they name the
    // uploaded chunks and each other, so they are sent in order, after
    // the uploads and before the transactions that install the packages.
    let mut structure_builder = TransactionBuilder::new(
        action_limit,
        |actions: Vec<Action>| -> Result<Vec<Action>, anyhow::Error> { Ok(actions) },
    );
    let schemas = apply_packages(
        &node_args.api,
        &mut client,
        &package_registry,
        to_install,
        uploader,
        &mut trx_builder,
        &mut upload_builder,
        &mut structure_builder,
        sender,
        compression_level,
        existing,
    )
    .await?;

    if trx_builder.num_transactions() != 0 {
        trx_builder.push(packages::Wrapper::pack_from(sender).removeOrder(id.clone()))?;
    }

    let afmt = ActionFormatter::with_schemas(
        schemas,
        HttpSchemaFetcher {
            client: &client,
            base_url: &node_args.api,
        },
    );

    let upload_transactions = upload_builder.finish()?;
    {
        let total_size = upload_transactions
            .iter()
            .map(|group| {
                group
                    .1
                    .iter()
                    .map(|actions| actions_size(actions))
                    .sum::<usize>()
            })
            .sum::<usize>();
        let progress = ProgressBar::new(total_size as u64).with_style(
            ProgressStyle::with_template("{wide_bar} {bytes}/{total_bytes}\n{msg}")?,
        );
        let mut running = Vec::new();
        progress.set_message("Uploading files");
        for (_label, transactions, _carry) in upload_transactions {
            for actions in transactions {
                let (client, progress, afmt) = (&client, &progress, &afmt);
                running.push(async move {
                    let len = actions_size(&actions) as u64;
                    sign_and_push(
                        &node_args.api,
                        client,
                        sig_args,
                        actions,
                        tx_args.trace,
                        tx_args.console,
                        Some(progress),
                        afmt,
                    )
                    .await?;
                    progress.inc(len);
                    Ok(())
                })
            }
        }
        let result: Result<_, anyhow::Error> = try_join_all(running).await;
        if result.is_ok() {
            progress.finish_and_clear();
        } else {
            progress.abandon();
        }
        result?;
    }

    let structure_transactions = structure_builder.finish()?;
    if structure_transactions
        .iter()
        .any(|group| !group.1.is_empty())
    {
        let progress = ProgressBar::new(structure_transactions.len() as u64).with_style(
            ProgressStyle::with_template("{wide_bar} {pos}/{len}\n{msg}")?,
        );
        push_action_groups(
            &node_args.api,
            &client,
            sig_args,
            structure_transactions,
            tx_args.trace,
            tx_args.console,
            &progress,
            &afmt,
        )
        .await?;
        progress.finish_and_clear();
    }

    if trx_builder.num_transactions() == 1 {
        auto_exec_cell.set(true);
    }
    let transactions = trx_builder.finish()?;

    let progress = ProgressBar::new(transactions.len() as u64).with_style(
        ProgressStyle::with_template("{wide_bar} {pos}/{len} packages\n{msg}")?,
    );

    let num_transactions: usize = transactions.iter().map(|group| group.1.len()).sum();

    push_action_groups(
        &node_args.api,
        &client,
        sig_args,
        transactions,
        tx_args.trace,
        tx_args.console,
        &progress,
        &afmt,
    )
    .await?;

    finish_progress(sig_args, progress, num_transactions);

    Ok(())
}

fn confirm_install(yes: bool, to_install: &[PackageOp]) -> Result<bool, anyhow::Error> {
    if to_install.is_empty() {
        eprintln!("Nothing to install.");
        return Ok(false);
    } else {
        eprintln!("The following changes will be applied:");
        to_install
            .iter()
            .map(|op| match op {
                PackageOp::Install(info) => format!("Install {}-{}", info.name, info.version),
                PackageOp::Replace(old, new) => {
                    if old.version == new.version {
                        format!("Reinstall {} {}", old.name, old.version)
                    } else {
                        format!("Upgrade {} {} -> {}", old.name, old.version, new.version)
                    }
                }
                PackageOp::Remove(meta) => format!("Remove {}-{}", meta.name, meta.version),
            })
            .for_each(|line| eprintln!("  {}", line));
    }

    if !yes {
        let term = Term::stderr();
        if term.is_term() {
            let proceed = Confirm::new()
                .with_prompt("Proceed?")
                .default(true)
                .interact_on(&term)?;
            if !proceed {
                eprintln!("Install aborted.");
                return Ok(false);
            }
        }
    }
    Ok(true)
}

async fn install(args: &InstallArgs) -> Result<(), anyhow::Error> {
    let mut client = build_client(&args.node_args).await?;
    let installed = if args.local {
        PackageList::local_installed(&args.node_args.api, &mut client).await?
    } else {
        PackageList::installed(&args.node_args.api, &mut client).await?
    };
    let mut package_registry = JointRegistry::new();
    let (files, packages) = FileSetRegistry::from_files(&args.packages)?;
    package_registry.push(files)?;
    add_package_registry(
        &args.node_args.api,
        Some(args.sender.into()),
        &args.package_source,
        client.clone(),
        &mut package_registry,
    )
    .await?;
    let to_install = installed
        .resolve_changes(&package_registry, &packages, args.reinstall, args.local)
        .await?;

    if !confirm_install(args.yes, &to_install)? {
        return Ok(());
    }

    if args.local {
        do_install_local(
            client,
            package_registry,
            installed,
            to_install,
            &args.node_args,
            args.compression_level,
        )
        .await?;
    } else {
        do_install(
            client,
            package_registry,
            to_install,
            args.sender.into(),
            &args.node_args,
            &args.sig_args,
            &args.tx_args,
            args.compression_level,
            installed,
        )
        .await?;
    }
    Ok(())
}

async fn post_local_info<'a>(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    info: &LocalPackageInfo,
    endpoint: &str,
) -> Result<(), anyhow::Error> {
    psibase::as_text(
        client
            .post(x_packages::SERVICE.url(base_url)?.join(endpoint)?)
            .json(info),
    )
    .await?;
    Ok(())
}

async fn put_local_manifest<'a, R: Read + Seek>(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    info: &LocalPackageInfo,
    package: &PackagedService<R>,
) -> Result<(), anyhow::Error> {
    let manifest = package.manifest();
    let mut manifest_encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut manifest_encoder, psio::to_ijson(&manifest).as_bytes())?;
    psibase::as_text(
        client
            .put(
                x_packages::SERVICE
                    .url(base_url)?
                    .join(&psibase::local_manifest_path(&info.handle))?,
            )
            .body(manifest_encoder.finish()?)
            .header("Content-Type", "application/json")
            .header("Content-Encoding", "gzip"),
    )
    .await?;
    Ok(())
}

async fn delete_local_manifest<'a>(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    info: &LocalPackageInfo,
) -> Result<(), anyhow::Error> {
    psibase::as_text(
        client
            .delete(
                x_packages::SERVICE
                    .url(base_url)?
                    .join(&psibase::local_manifest_path(&info.handle))?,
            )
            .json(&info),
    )
    .await?;
    Ok(())
}

async fn do_install_local<T: Read + Seek>(
    mut client: reqwest::Client,
    package_registry: JointRegistry<T>,
    installed: PackageList,
    to_install: Vec<PackageOp>,
    node_args: &NodeArgs,
    compression_level: u32,
) -> Result<(), anyhow::Error> {
    let progress = ProgressBar::new(to_install.len() as u64).with_style(
        ProgressStyle::with_template("{wide_bar} {pos}/{len}\n{msg}")?,
    );
    let mut schemas = SchemaMap::new();
    let to_install = fetch_packages(
        &package_registry,
        to_install,
        &installed,
        &NullSchemaFetcher,
        &mut schemas,
        &EssentialServices::empty(),
    )
    .await?;
    progress.set_message("Installing packages");
    let res: Result<(), anyhow::Error> = async {
        for op in to_install {
            match op {
                PackageOpFull::Install(mut package) => {
                    post_local_info(
                        &node_args.api,
                        &mut client,
                        &(&package).into(),
                        "/preinstall",
                    )
                    .await?;
                    put_local_manifest(&node_args.api, &mut client, &(&package).into(), &package)
                        .await?;
                    package
                        .install_local(&node_args.api, &mut client, compression_level)
                        .await?;
                    post_local_info(
                        &node_args.api,
                        &mut client,
                        &(&package).into(),
                        "/postinstall",
                    )
                    .await?;
                }
                PackageOpFull::Replace(old, mut package) => {
                    let old_info: LocalPackageInfo =
                        installed.get_by_name(&old.name)?.unwrap().into();
                    if old_info.handle == *package.handle() {
                        // The only reason to install a package that is identical
                        // to the currently installed package is to fix corrupted
                        // files. Nothing needs to be removed (in particular, the
                        // manifest must not be removed), and we don't need
                        // to keep track of partial success.
                        put_local_manifest(
                            &node_args.api,
                            &mut client,
                            &(&package).into(),
                            &package,
                        )
                        .await?;
                        package
                            .install_local(&node_args.api, &mut client, compression_level)
                            .await?;
                        post_local_info(
                            &node_args.api,
                            &mut client,
                            &(&package).into(),
                            "/postinstall",
                        )
                        .await?;
                    } else {
                        let old_manifest =
                            get_local_manifest(&node_args.api, &mut client, &old_info.handle)
                                .await?;
                        post_local_info(
                            &node_args.api,
                            &mut client,
                            &(&package).into(),
                            "/preinstall",
                        )
                        .await?;
                        put_local_manifest(
                            &node_args.api,
                            &mut client,
                            &(&package).into(),
                            &package,
                        )
                        .await?;
                        post_local_info(&node_args.api, &mut client, &old_info, "/prerm").await?;
                        package
                            .install_local(&node_args.api, &mut client, compression_level)
                            .await?;
                        old_manifest
                            .upgrade_local(&node_args.api, &mut client, package.manifest())
                            .await?;
                        delete_local_manifest(&node_args.api, &mut client, &old_info).await?;
                        post_local_info(&node_args.api, &mut client, &old_info, "/postrm").await?;
                        post_local_info(
                            &node_args.api,
                            &mut client,
                            &(&package).into(),
                            "/postinstall",
                        )
                        .await?;
                    }
                }
                PackageOpFull::Remove(meta) => {
                    let info: LocalPackageInfo = installed.get_by_name(&meta.name)?.unwrap().into();
                    let old_manifest =
                        get_local_manifest(&node_args.api, &mut client, &info.handle).await?;
                    post_local_info(&node_args.api, &mut client, &info, "/prerm").await?;
                    old_manifest
                        .remove_local(&node_args.api, &mut client)
                        .await?;
                    delete_local_manifest(&node_args.api, &mut client, &info).await?;
                    post_local_info(&node_args.api, &mut client, &info, "/postrm").await?;
                }
            }
            progress.inc(1);
        }
        Ok(())
    }
    .await;
    match res {
        Ok(()) => {
            said(progress, "Ok");
            Ok(())
        }
        Err(e) => {
            progress.abandon();
            Err(e)
        }
    }
}

async fn upgrade(args: &UpgradeArgs) -> Result<(), anyhow::Error> {
    let mut client = build_client(&args.node_args).await?;
    let installed = if args.local {
        PackageList::local_installed(&args.node_args.api, &mut client).await?
    } else {
        PackageList::installed(&args.node_args.api, &mut client).await?
    };
    let mut package_registry = JointRegistry::new();

    let (files, packages) = FileSetRegistry::from_files(&args.packages)?;
    package_registry.push(files)?;
    add_package_registry(
        &args.node_args.api,
        Some(args.sender.into()),
        &args.package_source,
        client.clone(),
        &mut package_registry,
    )
    .await?;

    let to_install = installed
        .resolve_upgrade(
            &package_registry,
            &packages,
            if args.latest {
                PackagePreference::Latest
            } else {
                PackagePreference::Compatible
            },
            args.local,
        )
        .await?;

    if !confirm_install(args.yes, &to_install)? {
        return Ok(());
    }

    if args.local {
        do_install_local(
            client,
            package_registry,
            installed,
            to_install,
            &args.node_args,
            args.compression_level,
        )
        .await
    } else {
        do_install(
            client,
            package_registry,
            to_install,
            args.sender.into(),
            &args.node_args,
            &args.sig_args,
            &args.tx_args,
            args.compression_level,
            installed,
        )
        .await
    }
}

async fn list(mut args: ListArgs) -> Result<(), anyhow::Error> {
    let mut client = build_client(&args.node_args).await?;
    // Resolve selection shortcuts
    if args.all || (!args.installed && !args.available && !args.updates) {
        args.installed = true;
        args.available = true;
        args.updates = true;
    }
    // Load the lists of packages that we need
    let installed = if args.local {
        PackageList::local_installed(&args.node_args.api, &mut client).await?
    } else {
        handle_unbooted(PackageList::installed(&args.node_args.api, &mut client).await)?
    };
    let reglist = if args.updates || args.available {
        let package_registry = get_package_registry(
            &args.node_args.api,
            Some(args.sender.into()),
            &args.package_source,
            client.clone(),
        )
        .await?;
        PackageList::from_registry(&FilteredRegistry::new(package_registry, args.local))?
    } else {
        PackageList::new()
    };

    // Show installed packages
    if args.installed || args.updates {
        for (name, version) in installed.max_versions()? {
            let updated = if args.updates {
                reglist.get_update(name, version)?
            } else {
                None
            };
            // The version installed, in another file than the one that
            // was installed: every build makes its packages at one version.
            let changed = args.updates
                && updated.is_none()
                && installed
                    .recorded_handle(name)
                    .is_some_and(|recorded| reglist.has_changed(name, version, recorded));
            if let Some(next_version) = updated {
                println!("{} {}->{}", name, version, next_version);
            } else if changed {
                println!("{} {} (changed)", name, version);
            } else if args.installed {
                println!("{} {}", name, version);
            }
        }
    }

    // Show packages that are not installed
    if args.available {
        for (name, version) in reglist.max_versions()? {
            if !installed.contains_package(name) {
                println!("{} {}", name, version);
            }
        }
    }

    Ok(())
}

async fn search(args: &SearchArgs) -> Result<(), anyhow::Error> {
    let mut client = build_client(&args.node_args).await?;
    let mut compiled = vec![];
    for pattern in &args.patterns {
        compiled.push(Regex::new(&("(?i)".to_string() + pattern))?);
    }
    let mut packages =
        handle_unbooted(PackageList::installed(&args.node_args.api, &mut client).await)?;

    // Locally installed packages might not be accessible, and we
    // can't reliably identify the error, because access may be
    // blocked by proxies.
    if let Ok(local) = PackageList::local_installed(&args.node_args.api, &mut client).await {
        for (meta, origin) in local.into_info() {
            packages.insert(meta, origin)
        }
    }

    let package_registry = get_package_registry(
        &args.node_args.api,
        Some(args.sender.into()),
        &args.package_source,
        client.clone(),
    )
    .await?;
    for info in package_registry.index()? {
        packages.insert_info(info)
    }
    let mut primary_matches = vec![];
    let mut secondary_matches = vec![];
    for (meta, _) in packages.into_info() {
        let mut name_matched = 0;
        let mut description_matched = 0;
        for re in &compiled[..] {
            if re.is_match(&meta.name) {
                name_matched += 1;
            } else if re.is_match(&meta.description) {
                description_matched += 1;
            } else {
                break;
            }
        }
        if name_matched == compiled.len() {
            primary_matches.push(meta);
        } else if name_matched + description_matched == compiled.len() {
            secondary_matches.push(meta);
        }
    }
    fn package_order(a: &Meta, b: &Meta) -> Ordering {
        a.name.cmp(&b.name).then_with(|| {
            Version::new(&b.version)
                .unwrap()
                .cmp(&Version::new(&a.version).unwrap())
        })
    }
    primary_matches.sort_unstable_by(package_order);
    primary_matches.dedup_by(|a, b| &a.name == &b.name);
    secondary_matches.sort_unstable_by(package_order);
    secondary_matches.dedup_by(|a, b| &a.name == &b.name);
    for result in primary_matches {
        println!("{} {}", result.name, result.version);
    }
    for result in secondary_matches {
        println!("{} {}", result.name, result.version);
    }
    Ok(())
}

struct ServicePrinter<'a> {
    service: AccountNumber,
    info: Option<&'a ServiceInfo>,
    data: &'a [PackageDataFile],
}

impl fmt::Display for ServicePrinter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(info) = &self.info {
            writeln!(f, "service: {}", self.service)?;
            if !info.flags.is_empty() {
                write!(f, "  flags:")?;
                for flag in &info.flags {
                    write!(f, " {}", flag)?;
                }
                writeln!(f, "")?;
            }
            if let Some(server) = &info.server {
                writeln!(f, "  server: {}", server)?;
            }
        } else {
            writeln!(f, "account: {}", self.service)?;
        }
        if !self.data.is_empty() {
            writeln!(f, "  files:")?;
            for file in self.data {
                writeln!(f, "    {}", &file.filename)?;
            }
        }
        Ok(())
    }
}

fn get_service_data(s: &[PackageDataFile], account: AccountNumber) -> &[PackageDataFile] {
    let key = account.to_string();
    let lower = s.partition_point(|file| &file.account.to_string() < &key);
    let upper = s.partition_point(|file| &file.account.to_string() <= &key);
    &s[lower..upper]
}

async fn show_package<T: PackageRegistry + ?Sized>(
    reg: &T,
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    package: &Meta,
    origin: &PackageOrigin,
    alt: Option<&(Meta, PackageOrigin)>,
) -> Result<(), anyhow::Error> {
    let mut manifest = get_manifest(reg, base_url, client, package, origin).await?;
    println!("name: {}-{}", &package.name, &package.version);
    let alt_version = if let Some((alt_package, _)) = alt {
        if &alt_package.version != &package.version {
            Some(&alt_package.version)
        } else {
            None
        }
    } else {
        None
    };
    match origin {
        PackageOrigin::Installed { .. } => {
            if let Some(alt_version) = alt_version {
                println!("status: upgrade to {} available", alt_version);
            } else {
                println!("status: installed");
            }
        }
        PackageOrigin::Repo { .. } => {
            if let Some(alt_version) = alt_version {
                println!("status: version {} installed", alt_version);
            } else {
                println!("status: not installed");
            }
        }
        PackageOrigin::Local { .. } => {
            if let Some(alt_version) = alt_version {
                println!("status: upgrade to {} available", alt_version);
            } else {
                println!("status: installed");
            }
        }
    }
    println!("description: {}", &package.description);
    let mut services: Vec<_> = manifest.services.into_iter().collect();
    services.sort_by(|lhs, rhs| lhs.0.to_string().cmp(&rhs.0.to_string()));
    manifest.data.sort_by(|lhs, rhs| {
        (lhs.account.to_string(), &lhs.filename).cmp(&(rhs.account.to_string(), &rhs.filename))
    });

    for account in &package.accounts {
        let info = services
            .binary_search_by(|service| service.0.to_string().cmp(&account.to_string()))
            .map_or(None, |idx| Some(&services[idx].1));
        print!(
            "{}",
            &ServicePrinter {
                service: *account,
                info,
                data: get_service_data(&manifest.data, *account)
            }
        );
    }
    Ok(())
}

// an unbooted chain has no packages installed
fn handle_unbooted<T: Default>(list: Result<T, anyhow::Error>) -> Result<T, anyhow::Error> {
    if let Err(e) = &list {
        if e.root_cause()
            .to_string()
            .contains("Node is not connected to any psibase network.")
        {
            return Ok(T::default());
        }
    }
    list
}

async fn package_info(args: &InfoArgs) -> Result<(), anyhow::Error> {
    let mut client = build_client(&args.node_args).await?;
    let mut installed =
        handle_unbooted(PackageList::installed(&args.node_args.api, &mut client).await)?;
    if let Ok(local) = PackageList::local_installed(&args.node_args.api, &mut client).await {
        for (meta, origin) in local.into_info() {
            installed.insert(meta, origin)
        }
    }
    let mut package_registry = JointRegistry::new();
    let (files, packages) = FileSetRegistry::from_files(&args.packages)?;
    package_registry.push(files)?;
    add_package_registry(
        &args.node_args.api,
        Some(args.sender.into()),
        &args.package_source,
        client.clone(),
        &mut package_registry,
    )
    .await?;
    let reglist = PackageList::from_registry(&package_registry)?;

    for package in &packages {
        if let Some((meta, origin)) = installed.get_by_name(package)? {
            let alt = reglist.get_by_ref(&PackageRef {
                name: meta.name.clone(),
                version: format!(">{}", &meta.version),
            })?;
            show_package(
                &package_registry,
                &args.node_args.api,
                &mut client,
                meta,
                origin,
                alt,
            )
            .await?;
        } else if let Some((meta, origin)) = reglist.get_by_name(package)? {
            let alt = installed.get_by_ref(&PackageRef {
                name: meta.name.clone(),
                version: "*".to_string(),
            })?;
            show_package(
                &package_registry,
                &args.node_args.api,
                &mut client,
                meta,
                origin,
                alt,
            )
            .await?;
        } else {
            eprintln!("Package {} not found", package);
        }
    }

    Ok(())
}

#[derive(Deserialize)]
struct LoginReply {
    access_token: String,
    token_type: String,
}

async fn prove_key(args: &ProveKeyArgs) -> Result<(), anyhow::Error> {
    let client = build_client(&args.node_args).await?;
    let key = match args.claim_service {
        Some(service) => args.key.clone().with_verifier(service)?,
        None => args.key.clone(),
    };
    let body = serde_json::json!({
        "account": args.account.to_string(),
        "claim": {"service": key.key.service.to_string(), "rawData": psio::to_hex(&key.key.rawData)},
    });
    let response = client
        .post(
            account!("x-admin")
                .url(&args.node_args.api)?
                .join("native/admin/keys/prove")?,
        )
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        return Err(anyhow!("{}: {}", status, psibase::refusal_words(&text)));
    }
    println!("{}", text);
    Ok(())
}

async fn handle_login(args: &LoginArgs) -> Result<(), anyhow::Error> {
    let client = build_client(&args.node_args).await?;

    let root_host = args
        .node_args
        .api
        .domain()
        .expect("api must use a domain name");
    let now = chrono::Utc::now();
    let expiration = TimePointSec::from_chrono_floor(now + chrono::Duration::seconds(10)).unwrap();
    // A login is good once: the node refuses one it has already exchanged
    // for a token ("Login already used", gofractally/psibase#2390). Its
    // expiry is a whole second, so two logins of one account made within
    // the same second would be the same bytes and the second refused
    // (gofractally/psibase#2441). When it is made, to the nanosecond, goes
    // into the login's own data, so each login is its own.
    let made_at = (now.timestamp_nanos_opt().unwrap_or_default() as u64 & 0xffff_ffff) as u32;
    let actions = vec![login_action(
        args.user.into(),
        transact::SERVICE,
        root_host,
        made_at,
    )];
    // A login is signed with the keys the account would sign a
    // transaction with: each claim names the id read for its key, from
    // the account's record first.
    let signs_for = psibase::SignsFor::of_actions(&actions, &args.key_of).with_key_of();
    let tapos = Tapos {
        expiration: expiration,
        flags: Tapos::DO_NOT_BROADCAST_FLAG,
        refBlockIndex: 0,
        claimBudget: 0,
    };
    let trx = Transaction {
        tapos: tapos,
        actions,
        claims: vec![],
    };

    // A login names no block. The ids and the pair of the node's signing
    // head, which its budget is counted in and its door holds it to, are
    // read from the node it is sent to. A refused login names a key that
    // signed as a key no account holds.
    let login = transact::SERVICE.url(&args.node_args.api)?.join("/login")?;
    let reply: LoginReply = psibase::login_at_head(
        &args.node_args.api,
        &client,
        &args.sign,
        &signs_for,
        trx,
        |signed| {
            as_json(
                client
                    .post(login)
                    .header("Content-Type", "application/octet-stream")
                    .header("Accept", "application/json")
                    .body(signed),
            )
        },
    )
    .await?;
    println!("{} {}", reply.token_type, reply.access_token);
    Ok(())
}

fn get_external(name: &OsString) -> Option<&str> {
    name.to_str()?
        .strip_prefix("psibase-")?
        .strip_suffix(".wasm")
}

fn list_external() -> Result<Vec<String>, anyhow::Error> {
    let command_path = data_directory()?.join("wasm");
    let mut result = Vec::new();
    for dir in command_path.read_dir()? {
        if let Some(name) = get_external(&dir?.file_name()) {
            result.push(name.to_string())
        }
    }
    Ok(result)
}

fn unrecognized_subcommand(command: &mut clap::Command, name: &OsString) -> ! {
    let mut command = std::mem::take(command);
    let mut err = clap::Error::new(clap::error::ErrorKind::InvalidSubcommand).with_cmd(&command);
    err.insert(
        clap::error::ContextKind::InvalidSubcommand,
        clap::error::ContextValue::String(name.to_string_lossy().to_string()),
    );
    err.insert(
        clap::error::ContextKind::Usage,
        clap::error::ContextValue::StyledStr(command.render_usage()),
    );
    err.exit();
}

fn handle_external(args: &Vec<OsString>) -> Result<(), anyhow::Error> {
    let psitest = find_psitest();
    let command_path = data_directory()?.join("wasm");
    let mut filename: OsString = "psibase-".to_string().into();
    filename.push(&args[0]);
    filename.push(".wasm");
    let wasm_file = command_path.join(filename);
    if !wasm_file.is_file() {
        let command = clap::Command::new("psibase");
        let mut command = BasicArgs::augment_args(command)
            .disable_help_subcommand(true)
            .disable_help_flag(true);
        command.build();
        unrecognized_subcommand(&mut command, &args[0]);
    }
    Err(std::process::Command::new(psitest)
        .arg(wasm_file)
        .args(&args[1..])
        .exec())?
}

fn print_subcommand_help<'a, I: Iterator<Item = &'a OsString>>(
    mut iter: I,
    command: &mut clap::Command,
) {
    if let Some(name) = iter.next() {
        if let Some(subcommand) = command.find_subcommand_mut(name) {
            print_subcommand_help(iter, subcommand)
        } else {
            unrecognized_subcommand(command, name);
        }
    } else {
        command.print_long_help().unwrap();
    }
}

fn print_help(subcommand: &[OsString]) -> Result<(), anyhow::Error> {
    let command = clap::Command::new("psibase");
    let mut command = BasicArgs::augment_args(command);
    if !subcommand.is_empty() {
        command.build();
        let mut iter = subcommand.iter();
        if let Some(command) = command.find_subcommand_mut(iter.next().unwrap()) {
            print_subcommand_help(iter, command);
        } else {
            let mut subcommand: Vec<_> = subcommand.iter().cloned().collect();
            subcommand.push(OsStr::new("--help").to_os_string());
            handle_external(&subcommand)?;
        }
    } else {
        command = command
            .disable_help_subcommand(true)
            .disable_help_flag(true);
        if let Ok(subcommands) = list_external() {
            for sub in subcommands {
                command = command.subcommand(clap::Command::new(sub));
            }
        }
        command.build();
        command.print_help()?;
    }
    Ok(())
}

fn parse_args() -> Result<BasicArgs, anyhow::Error> {
    let command = clap::Command::new("psibase");
    let mut command = BasicArgs::augment_args(command);
    // Only the root handles external commands. Restore clap's help on
    // built-in commands after the root settings have propagated.
    for sub in command.get_subcommands_mut() {
        *sub = std::mem::take(sub)
            .defer(|cmd| cmd.disable_help_flag(false).disable_help_subcommand(false));
    }
    command.build();
    Ok(BasicArgs::from_arg_matches(&command.get_matches())?)
}

struct LocalhostResolver {
    resolver: hyper_util::client::legacy::connect::dns::GaiResolver,
}

impl LocalhostResolver {
    fn new() -> LocalhostResolver {
        LocalhostResolver {
            resolver: hyper_util::client::legacy::connect::dns::GaiResolver::new(),
        }
    }
}

async fn forward_resolve(
    mut resolver: hyper_util::client::legacy::connect::dns::GaiResolver,
    mut name: hyper_util::client::legacy::connect::dns::Name,
) -> Result<reqwest::dns::Addrs, Box<dyn core::error::Error + Send + Sync>> {
    if name.as_str().ends_with(".localhost") {
        name = "localhost".parse().map_err(|err| Box::new(err))?
    }
    match resolver.call(name).await {
        Ok(addrs) => Ok(Box::new(addrs)),
        Err(err) => Err(Box::new(err)),
    }
}

impl reqwest::dns::Resolve for LocalhostResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(forward_resolve(
            self.resolver.clone(),
            name.as_str().parse().unwrap(),
        ))
    }
}

/// The `Authorization` header for a token as `psibase login` printed it
/// (`Bearer <token>`) or the token alone.
fn authorization_of(token: &str) -> Result<reqwest::header::HeaderValue, anyhow::Error> {
    let token = token.trim();
    let token = match token.split_once(char::is_whitespace) {
        Some((kind, rest)) if kind.eq_ignore_ascii_case("bearer") => rest.trim(),
        _ => token,
    };
    if token.is_empty()
        || token.eq_ignore_ascii_case("bearer")
        || token.contains(char::is_whitespace)
    {
        return Err(anyhow!(
            "--token takes what `psibase login` printed: `Bearer <token>`, or the token alone"
        ));
    }
    let mut value = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| anyhow!("--token holds a character no token has"))?;
    value.set_sensitive(true);
    Ok(value)
}

async fn build_client(node_args: &NodeArgs) -> Result<reqwest::Client, anyhow::Error> {
    let builder = apply_proxy(reqwest::Client::builder(), &node_args.proxy)?;
    // A node that requires a session before serving app queries lets a
    // local connection through when it carries this header. A node ignores
    // it on any other connection, so it is safe to send always.
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        "x-psibase-local",
        reqwest::header::HeaderValue::from_static("1"),
    );
    if let Some(token) = &node_args.token {
        headers.insert(reqwest::header::AUTHORIZATION, authorization_of(token)?);
    }
    let builder = match &node_args.ca {
        Some(ca) => builder.tls_certs_merge(psibase::authority_certificates(ca)?),
        None => builder,
    };
    Ok(builder
        .default_headers(headers)
        .gzip(true)
        .dns_resolver(Arc::new(LocalhostResolver::new()))
        .build()?)
}

#[cfg(test)]
mod signing_tests {
    use super::BasicArgs;
    use clap::Parser;

    /// `--key-of` is taken by a command that pushes and by `login`, as
    /// often as it is given; `VERIFIER=KEY` is no key to sign with.
    #[test]
    fn the_signing_options_name_accounts_and_keys_alone() {
        let parsed = BasicArgs::try_parse_from([
            "psibase", "login", "alice", "--key-of", "prod", "--key-of", "bob",
        ])
        .map(|_| ())
        .map_err(|e| e.to_string());
        assert_eq!(parsed, Ok(()));
        let parsed =
            BasicArgs::try_parse_from(["psibase", "login", "alice", "--key-of", "Not A Name"]);
        assert!(parsed.is_err());

        let key = psibase::generate_k1_private_key();
        let wif = psibase::wif_encode(&key.secret, key.compressed, key.network).unwrap();
        assert!(BasicArgs::try_parse_from(["psibase", "login", "alice", "-s", &wif]).is_ok());
        let refused = BasicArgs::try_parse_from([
            "psibase",
            "login",
            "alice",
            "-s",
            &format!("verify-k1={wif}"),
        ])
        .map(|_| ())
        .unwrap_err()
        .to_string();
        assert!(refused.contains("give the key alone"), "{refused}");
    }
}

#[cfg(test)]
mod boot_tests {
    use super::{BasicArgs, Command, Parser};

    #[test]
    fn boot_timeout_is_opt_in_and_bounded() {
        let parse = |extra: &[&str]| {
            let args = ["psibase", "boot", "-p", "lab"];
            let parsed = BasicArgs::try_parse_from(args.iter().chain(extra)).ok()?;
            let Command::Boot(boot) = parsed.command? else {
                return None;
            };
            Some(boot.boot_timeout)
        };
        assert_eq!(parse(&[]), Some(120));
        assert_eq!(parse(&["--boot-timeout", "420"]), Some(420));
        assert_eq!(parse(&["--boot-timeout", "0"]), None);
        assert_eq!(parse(&["--boot-timeout", "601"]), None);
    }
}

#[cfg(test)]
mod token_tests {
    use super::authorization_of;

    #[test]
    fn takes_what_login_printed_or_the_token_alone() {
        assert_eq!(
            authorization_of("Bearer abc.def").unwrap(),
            "Bearer abc.def"
        );
        assert_eq!(
            authorization_of("bearer  abc.def\n").unwrap(),
            "Bearer abc.def"
        );
        assert_eq!(authorization_of(" abc.def ").unwrap(), "Bearer abc.def");
    }

    #[test]
    fn refuses_what_is_no_token() {
        assert!(authorization_of("").is_err());
        assert!(authorization_of("Bearer ").is_err());
        assert!(authorization_of("Basic abc def").is_err());
    }
}

#[cfg(test)]
mod code_id_tests {
    use super::{code_id_output, BasicArgs, CodeIdArgs, Command};
    use clap::Parser;
    use psibase::services::setcode;
    use sha2::{Digest, Sha256};
    use std::path::{Path, PathBuf};

    /// A small module: no section but one custom one.
    const SMALL: &[u8] = b"\0asm\x01\0\0\0\0\x06\x04note\x2a";

    /// A module that is not small, and that a compressor makes much
    /// smaller: the same, with a custom section of 3,000 bytes after it.
    fn larger() -> Vec<u8> {
        let mut module = SMALL.to_vec();
        // The section: id 0, its size (3,005, as LEB128), a name of 4
        // bytes and the bytes.
        module.extend([0x00, 0xbd, 0x17, 0x04]);
        module.extend(b"data");
        module.extend((0..3000u32).map(|i| (i % 7) as u8));
        module
    }

    /// A folder of this test's own, beside the test program (inside the
    /// build tree), and the files written into it: removed when dropped.
    struct Files(PathBuf);

    impl Files {
        fn new(test: &str) -> Files {
            let folder = std::env::current_exe()
                .expect("the test program's path")
                .parent()
                .expect("its folder")
                .join(format!("code-id-{test}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).expect("the folder");
            Files(folder)
        }

        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, bytes).expect("the file");
            path
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The id of the code `deploy` would send for `module`: of the `code`
    /// argument of the action it forms, by the library's own id function.
    fn id_of_what_deploy_sends(module: &[u8]) -> [u8; 8] {
        let action = psibase::set_code_action(psibase::account!("alice"), module.to_vec());
        let sent: setcode::action_structs::setCode =
            psio::from_pssz(&action.rawData).expect("setCode's arguments");
        assert_ne!(sent.code, module, "what is sent is the module compressed");
        psibase::code_id(&Sha256::digest(&sent.code).into())
    }

    fn line(id: [u8; 8], file: &Path) -> String {
        let hex: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("{hex}  {}\n", file.display())
    }

    /// THE FAULTS THIS CATCHES: an id printed that is not the id the chain
    /// stores the file's code under when this tool deploys it (the id of
    /// the module's own bytes, which are not what is stored; another
    /// compression than `deploy` sends; other bytes of the hash than its
    /// first 8, or in another order); the ids of two files swapped; and
    /// the 8 raw bytes written as text, or with anything around them.
    #[test]
    fn the_id_printed_is_the_id_of_the_code_deploy_would_send() {
        let files = Files::new("printed");
        let larger = larger();
        let small_at = files.file("small.wasm", SMALL);
        let larger_at = files.file("larger.wasm", &larger);
        let small = id_of_what_deploy_sends(SMALL);
        let large = id_of_what_deploy_sends(&larger);
        assert_ne!(small, large);
        // The library's own id function, on the small module as the
        // library compresses one.
        assert_eq!(
            small,
            psibase::code_id(&Sha256::digest(psibase::compress_code(SMALL)).into())
        );
        // It is not the id of the module as it was built.
        assert_ne!(small, psibase::code_id(&Sha256::digest(SMALL).into()));

        let asked = |files: &[&PathBuf], raw: bool| {
            code_id_output(&CodeIdArgs {
                files: files.iter().map(|file| (*file).clone()).collect(),
                raw,
            })
            .expect("the files can be read")
        };
        assert_eq!(
            String::from_utf8(asked(&[&small_at, &larger_at], false)).expect("text"),
            line(small, &small_at) + &line(large, &larger_at)
        );
        assert_eq!(
            String::from_utf8(asked(&[&larger_at], false)).expect("text"),
            line(large, &larger_at)
        );
        assert_eq!(
            asked(&[&small_at, &larger_at], true),
            [small, large].concat()
        );
        assert_eq!(
            asked(&[&larger_at, &small_at], true),
            [large, small].concat()
        );
    }

    /// THE FAULT THIS CATCHES: a file that cannot be read printed with an
    /// id (of no bytes), or the ids of the files before it written as if
    /// all had been read. Nothing is written, and the file is named.
    #[test]
    fn a_file_that_cannot_be_read_is_named_and_nothing_is_printed() {
        let files = Files::new("unread");
        let small_at = files.file("small.wasm", SMALL);
        let missing = files.0.join("missing.wasm");
        for raw in [false, true] {
            let refused = code_id_output(&CodeIdArgs {
                files: vec![small_at.clone(), missing.clone()],
                raw,
            })
            .unwrap_err()
            .to_string();
            assert_eq!(refused, format!("Cannot read {}", missing.display()));
        }
    }

    /// THE FAULT THIS CATCHES: the subcommand under another name, taking
    /// no file, or `--raw` not taken.
    #[test]
    fn the_subcommand_takes_files_and_raw() {
        let parsed =
            |args: &[&str]| match BasicArgs::try_parse_from(args).map(|parsed| parsed.command) {
                Ok(Some(Command::CodeId(args))) => Ok((args.files, args.raw)),
                Ok(other) => panic!("parsed as {other:?}"),
                Err(why) => Err(why.kind()),
            };
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            parsed(&["psibase", "code-id", "a.wasm", "b.wasm"]),
            Ok((paths(&["a.wasm", "b.wasm"]), false))
        );
        assert_eq!(
            parsed(&["psibase", "code-id", "--raw", "a.wasm"]),
            Ok((paths(&["a.wasm"]), true))
        );
        assert_eq!(
            parsed(&["psibase", "code-id", "a.wasm", "--raw"]),
            Ok((paths(&["a.wasm"]), true))
        );
        assert_eq!(
            parsed(&["psibase", "code-id"]),
            Err(clap::error::ErrorKind::MissingRequiredArgument)
        );
    }
}

pub fn parse_api_endpoint(api_str: &str) -> Result<Url, anyhow::Error> {
    if let Ok(api_url) = Url::parse(api_str) {
        Ok(api_url)
    } else {
        let host_url = read_host_url(api_str)?;
        Ok(Url::parse(&host_url)?)
    }
}

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    // Before any argument is read: a key file named by `--sign` is loaded
    // while the arguments are parsed.
    psibase::set_signer_modules(Box::new(shipped_signer_module));
    let args = parse_args()?;
    if let Some(help) = &args.help {
        return print_help(help);
    }
    let Some(command) = args.command else {
        return print_help(&[]);
    };
    match command {
        Command::Boot(args) => boot(&args).await?,
        Command::Push(args) => push(args).await?,
        Command::Create(args) => create(&args).await?,
        Command::Modify(args) => modify(&args).await?,
        Command::Deploy(args) => deploy(&args).await?,
        Command::Upload(args) => {
            if args.recursive {
                if args.content_type.is_some() {
                    return Err(anyhow!("--recursive is incompatible with --content-type"));
                }
                upload_tree(&args).await?
            } else {
                upload(&args).await?
            }
        }
        Command::Publish(args) => publish(&args).await?,
        Command::Files(FilesCommand::Upload(args)) => files_upload(&args).await?,
        Command::Files(FilesCommand::Deploy(args)) => files_deploy(&args).await?,
        Command::Files(FilesCommand::List(args)) => files_list(&args).await?,
        Command::Files(FilesCommand::Ls(args)) => files_ls(&args).await?,
        Command::Files(FilesCommand::Id(args)) => files_id(&args)?,
        Command::Install(args) => install(&args).await?,
        Command::Upgrade(args) => upgrade(&args).await?,
        Command::List(args) => list(args).await?,
        Command::Search(args) => search(&args).await?,
        Command::Info(args) => package_info(&args).await?,
        Command::Login(args) => handle_login(&args).await?,
        Command::ProveKey(args) => prove_key(&args).await?,
        Command::Config(config) => handle_cli_config_cmd(&config)?,
        Command::Key(command) => handle_cli_key_cmd(&command)?,
        Command::CodeId(args) => code_id(&args)?,
        Command::Help { command } => print_help(&command)?,
        Command::External(argv) => handle_external(&argv)?,
    }

    Ok(())
}
