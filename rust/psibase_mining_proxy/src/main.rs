//! THE POOL-FACING PROGRAM OF MERGED MINING (gofractally/psibase#2506;
//! the design book's psi.md, "For pools", PS-R6). It runs beside a node
//! and answers, as an auxiliary chain's daemon would, the calls pool
//! software already makes: see `rpc.rs` for the calls and how this chain
//! fits them. A pool adds this program's address where it lists its
//! auxiliary chains' daemons.
//!
//! THE KEY. `submit` is a transaction, sent by the account given with
//! `--sender`, which pays for it; whoever sends, the account in the
//! commitment is credited. The key that signs is NOT read from a file and
//! not kept under a password: it is taken from the environment variable
//! `MINING_PROXY_KEY` (a private key's text, or a `pkcs11:` address of a
//! key in a hardware module, which is the form to prefer), held in memory
//! and written nowhere. With no key the transaction is sent unsigned,
//! which an account that accepts any sender allows.
//!
//! The calls are answered to anyone who can reach `--listen` (the local
//! machine by default) unless `MINING_PROXY_RPC_AUTH` is set to
//! `user:password`, which a caller must then give as HTTP Basic
//! credentials, as a daemon's `rpcuser` / `rpcpassword`.

mod rpc;
#[cfg(test)]
mod tests;

use anyhow::{anyhow, bail, Context};
use clap::Parser;
use mining_core::{hex, Hash, Proof};
use psibase::{AccountNumber, ServiceWrapper, SignedTransaction, SigningHead, Transaction};
use reqwest::Url;
use rpc::{Chain, Rpc, Work};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Parser, Debug)]
#[command(
    about = "Answers a pool's auxiliary-chain calls (createauxblock, submitauxblock, getauxblock) from a psibase chain's mining service"
)]
struct Args {
    /// A node of the chain: its root address, e.g. https://psibase.localhost:8080/
    node: Url,
    /// The account that sends `submit` and pays for it
    #[arg(long)]
    sender: String,
    /// The account credited when a call names none (default: the sender)
    #[arg(long)]
    account: Option<String>,
    /// Where pool software reaches this program
    #[arg(long, default_value = "127.0.0.1:8336")]
    listen: String,
    /// A certificate authority (PEM) the node's certificate is signed by
    #[arg(long)]
    ca: Option<std::path::PathBuf>,
}

struct Node {
    root: Url,
    client: reqwest::Client,
    sender: AccountNumber,
    key: Option<std::sync::Arc<dyn psibase::Signer>>,
}

impl Node {
    fn service(&self, service: &str, path: &str) -> anyhow::Result<Url> {
        let mut url = self.root.clone();
        let host = self
            .root
            .host_str()
            .ok_or_else(|| anyhow!("{} has no host", self.root))?;
        url.set_host(Some(&format!("{service}.{host}")))?;
        Ok(url.join(path)?)
    }

    async fn query(&self, query: &str) -> anyhow::Result<Value> {
        let url = self.service("mining", "/graphql")?;
        let reply: Value = self
            .client
            .post(url.clone())
            .header("Content-Type", "application/graphql")
            .body(format!("query {{ {query} }}"))
            .send()
            .await
            .with_context(|| format!("{url} did not answer"))?
            .json()
            .await
            .with_context(|| format!("{url} did not answer a query"))?;
        if let Some(error) = reply["errors"].get(0) {
            bail!(
                "{url}: {}",
                error["message"].as_str().unwrap_or("the query failed")
            );
        }
        Ok(reply["data"].clone())
    }

    /// The header of a transaction signed now: HASH mode
    /// (gofractally/psibase#2512). The proxy is software that signs and
    /// sends at once, with a key it holds: the transaction expires eight
    /// seconds after the HEAD BLOCK'S time, read with the block it names
    /// and signs for in one answer of the node (gofractally/psibase#3275).
    /// This computer's clock is not read.
    async fn head(&self) -> anyhow::Result<SigningHead> {
        psibase::get_signing_head(&self.root, self.client.clone()).await
    }

    /// Signs `action` against the node's head and sends it. Signed again,
    /// once, if the node says the expiration is outside its window (the
    /// head moved on between the reading and the push).
    ///
    /// MANY PER SECOND FOR ONE ACCOUNT are fine in this mode: nothing is
    /// counted per account. What tells two transactions apart is their
    /// bytes: every `submit` carries its own proof. Two `note`s signed
    /// against one head are the same transaction; the second is refused as
    /// a duplicate, which is what a second note of the same block is.
    async fn push(&self, action: psibase::Action) -> anyhow::Result<()> {
        psibase::with_one_resign(|| self.push_once(action.clone())).await
    }

    async fn push_once(&self, action: psibase::Action) -> anyhow::Result<()> {
        // The key's claim names the id of the code that checks it: the
        // one stored with the key in the sender's record, else the one the
        // key type's checker account holds now. Read from the node each
        // time, as the head is (doc/consensus/claims-build.md, 3.4).
        let public: Vec<Vec<u8>> = self.key.iter().map(|key| key.public_key()).collect();
        let signs_for = psibase::SignsFor::of_accounts(&[self.sender], &[]);
        let claims = psibase::get_key_claims(&self.root, &self.client, &public, &signs_for).await?;
        let head = self.head().await?;
        let tapos = header(&head, &claims)?;
        let packed = psio::to_pssz(&Transaction {
            tapos,
            actions: vec![action],
            claims,
        });
        // The key signs for the block the header names, by its whole id
        let to_sign = head
            .bytes_to_sign(&packed)
            .ok_or_else(|| anyhow!(psibase::NOT_THE_HEADS_BLOCK))?;
        let proofs = self
            .key
            .iter()
            .map(|key| key.sign(&to_sign).into())
            .collect();
        let signed = SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(packed),
            proofs,
            subjectiveData: None,
        };
        let url = self.service("transact", "/push_transaction")?;
        let reply = self
            .client
            .post(url.clone())
            .header("Content-Type", "application/octet-stream")
            .header("Accept", "application/json")
            .body(psio::to_pssz(&signed))
            .send()
            .await?;
        let status = reply.status();
        let text = reply.text().await?;
        let trace: Value =
            serde_json::from_str(&text).map_err(|_| anyhow!("{url} answered {status}: {text}"))?;
        match trace["error"].as_str() {
            Some(error) if !error.is_empty() => bail!("{error}"),
            _ => Ok(()),
        }
    }
}

impl Chain for Node {
    async fn work(&self, account: u64) -> Result<(Option<Work>, bool), String> {
        let name = AccountNumber::new(account);
        let fields = "chainId chainNumber blockId blockNum target commitment freshThrough pot";
        let data = self
            .query(&format!(
                "rules {{ pot }} noteDue work(account: \"{name}\") {{ {fields} }}"
            ))
            .await
            .map_err(|why| format!("{why:#}"))?;
        Work::read(&data, account)
    }

    async fn note(&self) -> Result<(), String> {
        self.push(mining::Wrapper::pack_from(self.sender).note())
            .await
            .map_err(|why| format!("{why:#}"))
    }

    async fn submit(&self, proof: Proof, block_id: Hash, account: u64) -> Result<(), String> {
        let action = mining::Wrapper::pack_from(self.sender).submit(
            proof,
            block_id,
            AccountNumber::new(account),
        );
        self.push(action).await.map_err(|why| format!("{why:#}"))
    }
}

/// The header of a transaction whose claims are `claims`, signed against
/// `head`: the head's own (HASH mode), with THE BUDGET STATED BY THE TYPE
/// OF THE KEY each claim is for, under the pair the head carries
/// (`SigningHead::hash_tapos_for_keys`: for each claim one `setup`, and
/// what the check of a key of its type needs on that chain). The proxy's
/// claims are its key's and no other: one, or none where it has no key,
/// and then the budget is 0.
///
/// No header, and so nothing signed, where the library has no need for
/// the key (it says why: bytes that are no key of a type it knows, a type
/// whose check is not measured) or the chain's limit does not cover the
/// check.
fn header(head: &SigningHead, claims: &[psibase::Claim]) -> anyhow::Result<psibase::Tapos> {
    head.hash_tapos_for_keys(claims.iter().map(|claim| &claim.rawData))
        .map_err(|why| anyhow!("no budget is stated for the key's check: {why}"))
}

/// The key, from the environment only.
fn key() -> anyhow::Result<Option<std::sync::Arc<dyn psibase::Signer>>> {
    let Ok(text) = std::env::var("MINING_PROXY_KEY") else {
        return Ok(None);
    };
    if std::path::Path::new(&text).exists() {
        bail!("MINING_PROXY_KEY names a file: a key is not read from disk. Give the key's text or a pkcs11: address");
    }
    psibase::load_private_key(&text)
        .map(Some)
        .map_err(|_| anyhow!("MINING_PROXY_KEY is not a private key or a pkcs11: address"))
}

const MAX_BODY: usize = 1 << 20;

/// One HTTP request: its body, if it is a POST with the credentials asked for.
async fn read_request(
    stream: &mut tokio::net::TcpStream,
    auth: Option<&str>,
) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        let n = stream
            .read(&mut chunk)
            .await
            .map_err(|_| "400 Bad Request")?;
        if n == 0 || bytes.len() > 16384 {
            return Err("400 Bad Request");
        }
        bytes.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&bytes[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    if !lines.next().unwrap_or("").starts_with("POST ") {
        return Err("405 Method Not Allowed");
    }
    let header = |name: &str| {
        head.split("\r\n").skip(1).find_map(|line| {
            line.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.trim().to_string())
        })
    };
    if let Some(wanted) = auth {
        use base64::Engine;
        let given = header("authorization")
            .and_then(|v| v.strip_prefix("Basic ").map(str::to_string))
            .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok());
        if given.as_deref() != Some(wanted.as_bytes()) {
            return Err("401 Unauthorized");
        }
    }
    let length: usize = header("content-length")
        .and_then(|v| v.parse().ok())
        .ok_or("411 Length Required")?;
    if length > MAX_BODY {
        return Err("413 Payload Too Large");
    }
    let mut body = bytes[head_end..].to_vec();
    while body.len() < length {
        let n = stream
            .read(&mut chunk)
            .await
            .map_err(|_| "400 Bad Request")?;
        if n == 0 {
            return Err("400 Bad Request");
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    Ok(body)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let mut builder = reqwest::Client::builder();
    if let Some(ca) = &args.ca {
        let pem = std::fs::read(ca).with_context(|| format!("cannot read {}", ca.display()))?;
        builder = builder.add_root_certificate(reqwest::Certificate::from_pem(&pem)?);
    }
    let name = |text: &str| {
        AccountNumber::from_exact(text).map_err(|_| anyhow!("{text} is not an account name"))
    };
    let sender = name(&args.sender)?;
    let account = args
        .account
        .as_deref()
        .map(name)
        .transpose()?
        .unwrap_or(sender);
    let key = key()?;
    if key.is_none() {
        eprintln!("MINING_PROXY_KEY is not set: transactions are sent unsigned, as {sender}");
    }
    let auth = std::env::var("MINING_PROXY_RPC_AUTH").ok();
    let mut rpc = Rpc::new(
        Node {
            root: args.node.clone(),
            client: builder.build()?,
            sender,
            key,
        },
        account.value,
    );
    // Said once at the start, so that a wrong node or a chain that does
    // not mine is known before a pool asks.
    match rpc.chain.work(account.value).await {
        Ok((Some(work), _)) => eprintln!(
            "block {} ({}), target {}, paying {account}",
            work.block_num,
            hex(&work.block_id),
            hex(&work.target)
        ),
        Ok((None, _)) => eprintln!(
            "the mining service has noted no recent block: one is noted at the first call"
        ),
        Err(why) => eprintln!("the node does not give work yet: {why}"),
    }
    let listener = tokio::net::TcpListener::bind(&args.listen)
        .await
        .with_context(|| format!("cannot listen on {}", args.listen))?;
    eprintln!("listening on {}", args.listen);
    // One call at a time: a pool makes few, and each is answered from the node.
    loop {
        let (mut stream, _) = listener.accept().await?;
        let (status, body) = match tokio::time::timeout(
            std::time::Duration::from_secs(30),
            read_request(&mut stream, auth.as_deref()),
        )
        .await
        {
            Ok(Ok(body)) => ("200 OK", rpc.answer(&body).await.to_string()),
            Ok(Err(status)) => (status, String::new()),
            Err(_) => continue,
        };
        let extra = if status.starts_with("401") {
            "WWW-Authenticate: Basic realm=\"jsonrpc\"\r\n"
        } else {
            ""
        };
        let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n{body}", body.len());
        let _ = stream.write_all(reply.as_bytes()).await;
        let _ = stream.shutdown().await;
    }
}
