// cargo build -r --bin burst-transfer --manifest-path rust/Cargo.toml --target-dir build/rust
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use anyhow::{anyhow, Context};

use psibase::services::token_types::Quantity;
use psibase::services::tokens::{Address, Wrapper as Tokens, STATE_ACCEPT};
use psibase::{
    new_account_action, preapprove_action, ActionFormatter, AnyPrivateKey, HttpSchemaFetcher,
    PackageList, ServiceWrapper, TraceFormat,
};

const ACCOUNTS_PER_SETUP: usize = 10;
const MAX_ERRORS: u32 = 10;

static ERROR_COUNT: AtomicU32 = AtomicU32::new(0);

fn record_error() -> Result<(), anyhow::Error> {
    let n = ERROR_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    if n >= MAX_ERRORS {
        return Err(anyhow!("stopped after {} errors", MAX_ERRORS));
    }
    Ok(())
}

fn quota_exhausted() -> bool {
    ERROR_COUNT.load(Ordering::Relaxed) >= MAX_ERRORS
}

fn parse_api_endpoint(api_str: &str) -> Result<url::Url, anyhow::Error> {
    if let Ok(api_url) = url::Url::parse(api_str) {
        Ok(api_url)
    } else {
        let host_url = psibase::cli::config::read_host_url(api_str)?;
        Ok(url::Url::parse(&host_url)?)
    }
}

/// Randomly push transfers to a blockchain in bursts.
///
/// The transfers are of one token of the `tokens` service, between the own
/// balances of accounts this tool creates. Each new account accepts the
/// token and takes deposits of it at once, and is funded by --funder, which
/// must hold the token (on a test chain: the TestUsers package gives `alice`
/// token 1).
#[derive(clap::Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct Args {
    /// API Endpoint URL or host alias from `psibase config`
    #[clap(
        short = 'a',
        long,
        value_name = "URL_OR_HOST_ALIAS",
        default_value = "http://psibase.localhost:8080/",
        value_parser = parse_api_endpoint
    )]
    api: url::Url,

    /// Sign with this key (repeatable). Which code checks its signature
    /// is read from the chain with the head: from the record of --funder
    /// or of a --key-of account that holds the key, otherwise from the
    /// node's list of the chain's key checkers.
    #[clap(short = 's', long, value_name = "KEY")]
    sign: Vec<AnyPrivateKey>,

    /// An account whose key a --sign key is, beside --funder: the account
    /// whose key authorizes `root`, which creates the accounts (the
    /// producer's). Repeatable. For a key it holds its record decides,
    /// before --funder's: if --funder holds the same key under another
    /// checker, the setup is taken and the transfers are refused. Records
    /// of auth-multi (a shared account's member keys) are not read, and
    /// this option does not reach them.
    #[clap(long, value_name = "ACCOUNT", value_parser = psibase::AccountNumber::from_exact)]
    key_of: Vec<psibase::AccountNumber>,

    /// Token id
    #[clap(required = true)]
    token_id: u32,

    /// Number of random accounts to create and use as transfer participants
    #[clap(required = true)]
    account_count: usize,

    /// Account that holds the token and funds each new account (signs with --sign)
    #[clap(long, value_name = "ACCOUNT", default_value = "alice", value_parser = psibase::AccountNumber::from_exact)]
    funder: psibase::AccountNumber,

    /// Amount of the token (in its smallest unit) each new account is given;
    /// every transfer moves 1
    #[clap(long, default_value_t = 1000000)]
    fund: u64,

    /// Number of transactions in each burst
    #[clap(short = 'b', long, default_value_t = 1)]
    burst_size: u32,

    /// Number of transfer actions in each transaction
    #[clap(short = 'A', long, default_value_t = 1)]
    actions: u32,

    /// Target interval in milliseconds between the start of each burst.
    /// If this is 0, then maintain <BURST_SIZE> transactions in flight.
    #[clap(short = 'd', long, default_value_t = 1000)]
    delay: u32,

    /// Controls how transaction traces are reported. `error` and `stack`
    /// only print failed traces; use `full` or `json` to print successful traces.
    #[clap(long, value_name = "FORMAT", default_value = "stack")]
    trace: TraceFormat,

    /// Controls whether the transaction's console output is shown
    #[clap(long, action=clap::ArgAction::Set, require_equals=true, default_value="true", default_missing_value="true")]
    console: bool,
}

#[derive(Debug, serde::Deserialize)]
struct TokenRecord {
    id: u32,
}

#[derive(Debug, serde::Deserialize)]
struct TokenQuery {
    token: Option<TokenRecord>,
}

async fn lookup_token(api: &url::Url, token_id: u32) -> Result<Option<TokenRecord>, anyhow::Error> {
    let body = format!("query {{ token(tokenId: {}) {{ id }} }}", token_id);
    let mut client = reqwest::Client::new();
    Ok(
        psibase::gql_query::<TokenQuery>(api, &mut client, Tokens::SERVICE, body)
            .await?
            .token,
    )
}

fn random_account_name() -> psibase::AccountName {
    let bytes: Vec<u8> = (0..7).map(|_| b'a' + (rand::random::<u8>() % 26)).collect();
    std::str::from_utf8(&bytes).unwrap().parse().unwrap()
}

fn account_names(accounts: &[psibase::AccountName]) -> String {
    accounts
        .iter()
        .map(|account| account.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What is read from the node before a transaction is formed: the head to
/// sign for, and each --sign key with the id its claim names
/// (doc/consensus/claims-build.md, 3.4). The id is the one stored with
/// the key for --funder or a --key-of account, else the one the key
/// type's checker account holds now. Read with every head, never kept.
/// `auth-sig` is asked about those accounts only: not about `root`,
/// which sends the setup, and not about the accounts the setup makes,
/// which send transfers.
async fn read_signing(
    args: &Args,
    client: &reqwest::Client,
) -> Result<(psibase::SigningHead, Vec<psibase::CheckedKey>), anyhow::Error> {
    let signs_for = psibase::SignsFor::of_accounts(&[args.funder], &args.key_of).with_key_of();
    let keys = psibase::get_checked_keys(&args.api, client, &args.sign, &signs_for).await?;
    let head = psibase::get_signing_head(&args.api, client.clone()).await?;
    Ok((head, keys))
}

// Hash mode (gofractally/psibase#2512): the tapos is read just before each
// burst and the expiration is that head's time + 8 seconds.
fn build_transaction(
    actions: Vec<psibase::Action>,
    ref_block: &psibase::SigningHead,
) -> psibase::Transaction {
    psibase::Transaction {
        tapos: ref_block.hash_tapos(),
        actions,
        claims: vec![],
    }
}

async fn push_setup(
    args: &Args,
    new_accounts: &[psibase::AccountName],
    ref_block: &psibase::SigningHead,
    keys: &[psibase::CheckedKey],
    client: &reqwest::Client,
    afmt: &ActionFormatter<'_, HttpSchemaFetcher<'_>>,
) -> Result<(), anyhow::Error> {
    let sender = psibase::services::producers::ROOT;
    let mut actions = Vec::new();
    for account in new_accounts {
        if let Some(preapprove) = preapprove_action(sender, account.number()) {
            actions.push(preapprove);
        }
        actions.push(new_account_action(sender, *account));
    }
    let trx = build_transaction(actions, ref_block);

    psibase::push_transaction(
        &args.api,
        client.clone(),
        psio::to_pssz(&psibase::sign_transaction(trx, ref_block, keys)?),
        args.trace,
        args.console,
        None,
        &afmt,
    )
    .await?;

    // The accounts exist now. Each accepts the token and takes deposits of
    // it at once, so that what it is sent lands in its balance; then the
    // funder pays it.
    let mut actions = Vec::new();
    for account in new_accounts {
        actions.push(Tokens::pack_from(account.number()).accept(args.token_id));
        actions.push(Tokens::pack_from(account.number()).setState(args.token_id, STATE_ACCEPT));
        actions.push(Tokens::pack_from(args.funder).transfer(
            args.token_id,
            Address::own(args.funder),
            Address::own(account.number()),
            Quantity::from(args.fund),
            "burst-transfer".into(),
            Vec::new(),
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        ));
    }

    let trx = build_transaction(actions, ref_block);

    psibase::push_transaction(
        &args.api,
        client.clone(),
        psio::to_pssz(&psibase::sign_transaction(trx, ref_block, keys)?),
        args.trace,
        args.console,
        None,
        &afmt,
    )
    .await
}

async fn transfer_impl(
    args: &Args,
    accounts: &[psibase::AccountNumber],
    token_id: u32,
    counter: &AtomicI32,
    ref_block: &psibase::SigningHead,
    keys: &[psibase::CheckedKey],
    client: &reqwest::Client,
    afmt: &ActionFormatter<'_, HttpSchemaFetcher<'_>>,
) -> Result<(), anyhow::Error> {
    let from = accounts[rand::random::<usize>() % accounts.len()];
    let mut to = from;
    while to == from {
        to = accounts[rand::random::<usize>() % accounts.len()];
    }
    let mut actions = Vec::new();
    for _ in 0..args.actions {
        let memo = format!(
            "memo {}",
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
        );
        actions.push(Tokens::pack_from(from).transfer(
            token_id,
            Address::own(from),
            Address::own(to),
            Quantity::from(1u64),
            memo.try_into()?,
            Vec::new(),
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        ));
    }
    let trx = build_transaction(actions, ref_block);

    psibase::push_transaction_optimistic(
        &args.api,
        client.clone(),
        psio::to_pssz(&psibase::sign_transaction(trx, ref_block, keys)?),
        args.trace,
        args.console,
        None,
        &afmt,
    )
    .await?;
    Ok(())
}

/// A transfer's push that failed, as it is printed. The library's push
/// has named the failure ("Failed to push transaction"), so it is not
/// named again: only the line of a key that signed as a key no account
/// holds is added, where the node refused what was sent
/// (`psibase::refused_key_line`).
fn failed_transfer(keys: &[psibase::CheckedKey], failure: anyhow::Error) -> anyhow::Error {
    match psibase::refused_key_line(keys, &failure) {
        Some(line) => failure.context(line),
        None => failure,
    }
}

async fn transfer(
    args: &Args,
    accounts: &[psibase::AccountNumber],
    token_id: u32,
    counter: &AtomicI32,
    ref_block: &psibase::SigningHead,
    keys: &[psibase::CheckedKey],
    repeat: bool,
    client: &reqwest::Client,
    afmt: &ActionFormatter<'_, HttpSchemaFetcher<'_>>,
) -> Result<usize, anyhow::Error> {
    loop {
        if quota_exhausted() {
            return Err(anyhow!("stopped after {} errors", MAX_ERRORS));
        }
        let transferred = match transfer_impl(
            args, accounts, token_id, counter, ref_block, keys, client, afmt,
        )
        .await
        .map_err(|failure| failed_transfer(keys, failure))
        {
            Ok(()) => true,
            Err(e) => {
                println!("Transfer error | {:?}", e);
                record_error()?;
                false
            }
        };
        if !repeat {
            return Ok(usize::from(transferred));
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    let args = <Args as clap::Parser>::parse();
    if args.account_count < 2 {
        return Err(anyhow!("account_count must be at least 2"));
    }

    let mut client = reqwest::Client::new();
    let installed = PackageList::installed(&args.api, &mut client)
        .await
        .context("Failed to list installed packages")?;
    if !installed.contains_package("Tokens") {
        return Err(anyhow!(
            "burst-transfer depends on the Tokens package; install it before running"
        ));
    }

    let tok = match lookup_token(&args.api, args.token_id)
        .await
        .context("Failed to look up the token")?
    {
        Some(tok) => tok,
        None => return Err(anyhow!("Can not find token {}", args.token_id)),
    };

    let afmt = ActionFormatter::new(HttpSchemaFetcher {
        client: &client,
        base_url: &args.api,
    });

    println!(
        "burst-transfer | api: {} | token: #{} | funder: {} | accounts: {} | burst: {} tx x {} actions | delay: {}ms",
        args.api, tok.id, args.funder, args.account_count, args.burst_size, args.actions, args.delay
    );

    let counter = AtomicI32::new(0);
    let mut accounts: Vec<psibase::AccountNumber> = Vec::with_capacity(args.account_count);

    while accounts.len() < args.account_count {
        let signing = read_signing(&args, &client)
            .await
            .context("Failed to get tapos");
        match signing {
            Err(e) => {
                println!("TAPOS error | {:?}", e);
                record_error()?;
            }
            Ok((ref_block, keys)) => {
                let n = std::cmp::min(ACCOUNTS_PER_SETUP, args.account_count - accounts.len());
                let new_accounts: Vec<_> = (0..n).map(|_| random_account_name()).collect();
                // The setup is sent as `root`, by the producer's key. Where
                // the node refuses it, the error names a key that signed as
                // a key no account holds: --key-of was not given, or the
                // account it named does not hold the key. It names the
                // accounts `auth-sig` was asked about (--funder and the
                // named ones), and `root` is not one of them.
                const FAILED: &str = "Failed to push setup transaction";
                match push_setup(&args, &new_accounts, &ref_block, &keys, &client, &afmt)
                    .await
                    .map_err(|failure| psibase::failed_send(FAILED, &keys, failure))
                {
                    Err(e) => {
                        println!("Setup error | {:?}", e);
                        record_error()?;
                    }
                    Ok(()) => {
                        let created_names = account_names(&new_accounts);
                        let added = new_accounts.len();
                        accounts.extend(new_accounts.iter().map(psibase::AccountName::number));
                        println!(
                            "Setup | +{} accounts ({}/{})",
                            added,
                            accounts.len(),
                            args.account_count
                        );
                        println!("  {}", created_names);
                    }
                }
            }
        }
    }

    loop {
        let batch_start = tokio::time::Instant::now();
        let signing = read_signing(&args, &client)
            .await
            .context("Failed to get tapos");
        match signing {
            Err(e) => {
                println!("TAPOS error | {:?}", e);
                record_error()?;
            }
            Ok((ref_block, keys)) => {
                let repeat = args.delay == 0;
                let mut transfers = Vec::new();
                for _ in 0..args.burst_size {
                    transfers.push(transfer(
                        &args, &accounts, tok.id, &counter, &ref_block, &keys, repeat, &client,
                        &afmt,
                    ));
                }
                if repeat {
                    println!(
                        "Batch | transferred continuously | maintaining {} in-flight transactions",
                        args.burst_size
                    );
                }
                let transferred: usize = futures::future::try_join_all(transfers)
                    .await?
                    .into_iter()
                    .sum();
                println!("Batch | transferred {}/{} tx", transferred, args.burst_size);
            }
        }
        if args.delay > 0 {
            let delay = tokio::time::Duration::from_millis(args.delay.into());
            if let Some(remaining) = delay.checked_sub(batch_start.elapsed()) {
                tokio::time::sleep(remaining).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::str::FromStr;

    /// A node, on the loopback, that answers one push by refusing it
    /// (status 500, the words as text). Gives the address it listens on.
    fn a_node_that_refuses(words: &'static str) -> std::net::SocketAddr {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            // The request's head; the push below has no body
            let (mut request, mut piece) = (Vec::new(), [0u8; 4096]);
            while !request.windows(4).any(|four| four == b"\r\n\r\n") {
                let read = stream.read(&mut piece).unwrap();
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&piece[..read]);
            }
            let reply = format!(
                "HTTP/1.1 500 Played\r\nContent-Type: text/plain\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{words}",
                words.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
        });
        address
    }

    #[tokio::test]
    async fn a_refused_transfer_is_named_once_and_names_the_key() {
        const WORDS: &str = "Authorization for a1b2c3d4 failed";
        let address = a_node_that_refuses(WORDS);
        // The chain's address as the tool is given it; the push service's
        // name is found on the loopback and nowhere else.
        let url = url::Url::parse(&format!("http://node.test:{}/", address.port())).unwrap();
        let client = reqwest::Client::builder()
            .no_proxy()
            .resolve("transact.node.test", address)
            .build()
            .unwrap();
        let afmt = ActionFormatter::new(HttpSchemaFetcher {
            client: &client,
            base_url: &url,
        });
        // A key that took the list's id: `auth-sig` holds it for none of
        // the accounts it was asked about.
        let key = psibase::generate_k1_private_key();
        let wif = psibase::wif_encode(&key.secret, key.compressed, key.network).unwrap();
        let asked = psibase::SignsFor::of_accounts(&[], &[]).with_key_of();
        let keys = [AnyPrivateKey::from_str(&wif)
            .unwrap()
            .checked_by_the_list([7; 32].into(), &asked)];

        // The push a transfer makes (what it sends is nothing to a node
        // that refuses it), and what is printed of its failure.
        let failure = psibase::push_transaction_optimistic(
            &url,
            client.clone(),
            vec![],
            TraceFormat::Error,
            false,
            None,
            &afmt,
        )
        .await
        .unwrap_err();
        let printed = format!("{:?}", failed_transfer(&keys, failure));
        assert!(printed.contains(WORDS), "{printed}");
        assert_eq!(
            printed.matches("Failed to push transaction").count(),
            1,
            "{printed}"
        );
        assert!(
            printed.contains("signed as a key no account holds"),
            "{printed}"
        );
    }
}
