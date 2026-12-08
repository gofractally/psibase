//! The node, as clpsi reaches it: HTTP for queries, transactions, sign-in
//! and an app's files; the WebSocket of the event socket.

use anyhow::{anyhow, bail, Context, Result};
use psibase::{AccountNumber, Tapos, TimePointSec, Transaction, TransactionTrace};
use reqwest::Url;
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
pub type Socket = WebSocketStream<Box<dyn Io>>;

/// Names under `localhost` are this machine, as browsers have it.
struct LocalhostResolver;

fn is_localhost(name: &str) -> bool {
    name == "localhost" || name.ends_with(".localhost")
}

impl reqwest::dns::Resolve for LocalhostResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs: Vec<SocketAddr> = if is_localhost(&host) {
                vec![SocketAddr::from(([127, 0, 0, 1], 0))]
            } else {
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect()
            };
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

#[derive(Clone)]
pub struct Node {
    pub api: Url,
    proxy: Option<Url>,
    cacert: Option<Vec<u8>>,
    client: reqwest::Client,
    pub token: Option<String>,
}

/// A push's reply: the trace, and the two things its headers can say of
/// blocks. They are different things and neither is made from the other.
pub struct Pushed {
    pub trace: TransactionTrace,
    /// The block the transaction is IN: `Psibase-In-Block`, the node's own
    /// word, which it gives on a reply sent from inside the block the
    /// transaction executes in (the block is not finished, so it has no id
    /// yet). A reply without it names no block, and none is guessed: "the
    /// reply's stamp + 1" holds only for a reply sent at application and is
    /// wrong for every other (a transaction already applied that is pushed
    /// again is answered later, as of a later head, with no such header).
    pub in_block: Option<u32>,
    /// The block the reply itself is of (`Psibase-Block`): the head of the
    /// run that answered. Where the transaction is applied, its write is in
    /// the state as of that block at the latest by the reply that names no
    /// block; it is never the transaction's block.
    pub stamp: Option<psibase_client_plugin::stamp::Stamp>,
}

/// How a push was answered.
pub enum PushReply {
    /// The node looked at the transaction: its trace says what became of it.
    Answered(Pushed),
    /// The node did NOT look at it, and says so in these words: it was
    /// pushed for a block (`after`) the node's head did not reach in the
    /// node's time, or is too far from, or the node holds nothing for
    /// this request. Nothing was run and nothing is applied.
    NotTried(String),
}

/// Where a transaction is pushed: answered when applied; and, with
/// `after`, tried by the node only at that block or later.
pub fn push_path(after: Option<u32>) -> String {
    match after {
        Some(block) => format!("/push_transaction?wait_for=applied&after={block}"),
        None => "/push_transaction?wait_for=applied".to_string(),
    }
}

/// How every sentence of the node's begins when it did not try a pushed
/// transaction. It MIRRORS the service that answers a push,
/// `packages/system/Transact/src/RTransact.cpp`, which has no constant
/// for it: each sentence is the format string of one function there,
/// `notTriedTooFar` (409), `notTriedGivenUp` (409), `notTriedLate` (409),
/// `notTriedNoSession` (401), `notTriedTooLarge` (413), `notTriedTooMany`
/// (429) and `notTriedFull` (503), and every one begins with these words.
/// The test `the_nodes_not_tried_sentences_are_the_ones_read_here` reads
/// that source file: a sentence reworded there, one added under another
/// beginning, or a 409 given another meaning, fails that test.
const NOT_TRIED_BEGINS: &str = "Not tried";

/// What the node says when it did not try a transaction pushed with
/// `after`: any refusal whose text begins `NOT_TRIED_BEGINS`, whatever its
/// status, or a 409 in any words (RTransact answers 409 for nothing
/// else). The node's own words, or words for a 409 that has none.
pub fn not_tried(status: u16, text: &str) -> Option<String> {
    let text = text.trim();
    if text.starts_with(NOT_TRIED_BEGINS) {
        return Some(text.to_string());
    }
    (status == 409).then(|| match text.is_empty() {
        true => format!("{NOT_TRIED_BEGINS}: the node did not say why (409)"),
        false => format!("{NOT_TRIED_BEGINS}: {text}"),
    })
}

#[derive(Deserialize)]
struct LoginReply {
    access_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaposHead {
    pub ref_block_suffix: u32,
    pub ref_block_index: u8,
}

/// How the error of a sign-in begins when the node says the key is not the
/// account's (`Login failed`), and only then: what "the key was replaced"
/// is told from.
pub const KEY_REFUSED: &str = "sign-in refused";

/// What a refusal of `/login` says (gofractally/psibase#2441).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// `Login failed`: the signature is not of the account's key.
    NotTheKey,
    /// `Login already used`: these very bytes were exchanged for a token
    /// before. Nothing about the key.
    AlreadyUsed,
    /// Anything else: the reply's own text is what there is to say.
    Other,
}

pub fn refusal(reply: &str) -> Refusal {
    if reply.contains("Login already used") {
        Refusal::AlreadyUsed
    } else if reply.contains("Login failed") {
        Refusal::NotTheKey
    } else {
        Refusal::Other
    }
}

/// The login of `user` at `host`, made at `now`. Its expiry is a whole
/// second, so the millisecond it is made in goes into a field of the
/// reference block, which a login that is never broadcast has no other use
/// for: two logins of one account in one second are not the same bytes
/// (as the browser's plugin does, packages/system/Transact/plugin/transact).
pub fn login_transaction(user: AccountNumber, host: &str, now: chrono::DateTime<chrono::Utc>) -> Result<Transaction> {
    let expiration = TimePointSec::from_chrono_floor(now + chrono::Duration::seconds(10)).ok_or_else(|| anyhow!("the clock is out of range"))?;
    let made_at = (now.timestamp_millis() as u64 & 0xffff_ffff) as u32;
    Ok(Transaction {
        tapos: Tapos { expiration, refBlockSuffix: made_at, flags: Tapos::DO_NOT_BROADCAST_FLAG, refBlockIndex: 0 },
        actions: vec![psibase::login_action(user, psibase::services::transact::SERVICE, host)],
        claims: vec![],
    })
}

/// What a request for a file of an app's site says it takes. A site kept
/// in Files stores a file compressed (Brotli) where that saves space and
/// sends it only so (`Content-Encoding: br`, gofractally/psibase#2430): a
/// request that does not take Brotli is refused. `sites` sends Brotli or
/// gzip as the file was uploaded.
const SITE_ENCODINGS: &str = "br, gzip";
/// The most a site's file may be once decompressed: more is refused.
const SITE_FILE_MOST: usize = 256 << 20;

/// The file a reply carries: its body, decompressed if it was sent as
/// Brotli. (The tag a site gives a file names what is STORED; what clpsi
/// runs, keeps by its hash and compares with the web terminal's is the
/// file itself, as a browser's `fetch` hands it over.)
async fn site_file(service: &str, path: &str, reply: reqwest::Response) -> Result<Vec<u8>> {
    let brotli = reply.headers().get("content-encoding").and_then(|value| value.to_str().ok()).is_some_and(|value| value.trim().eq_ignore_ascii_case("br"));
    let body = reply.bytes().await?.to_vec();
    if !brotli {
        return Ok(body);
    }
    psibase::files_format::compress::decompress(&body, SITE_FILE_MOST).ok_or_else(|| anyhow::anyhow!("{service}{path}: sent as Brotli, and what arrived is not a Brotli stream of a file of at most {SITE_FILE_MOST} bytes"))
}

impl Node {
    pub fn new(api: &str, proxy: Option<&str>, cacert: Option<&str>, local: bool) -> Result<Node> {
        let api = Url::parse(api).with_context(|| format!("not a node address: {api}"))?;
        if api.domain().is_none() {
            bail!("the node's address must be a domain name (apps are its subdomains): {api}");
        }
        let proxy = proxy.map(Url::parse).transpose().context("not a proxy address")?;
        let cacert = cacert.map(|path| std::fs::read(path).with_context(|| format!("reading {path}"))).transpose()?;
        let mut builder = psibase::apply_proxy(reqwest::Client::builder(), &proxy)?
            .gzip(true)
            // A connection the node has closed while it lay idle fails the
            // next request on it, and a transaction is not something to
            // send twice on a guess: every request gets its own connection.
            .pool_max_idle_per_host(0)
            .dns_resolver(Arc::new(LocalhostResolver));
        if let Some(pem) = &cacert {
            builder = builder.add_root_certificate(reqwest::Certificate::from_pem(pem)?);
        }
        if local {
            // An operator's allowance: a node that answers only the signed-in
            // lets a local connection through when it says so.
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert("x-psibase-local", reqwest::header::HeaderValue::from_static("1"));
            builder = builder.default_headers(headers);
        }
        Ok(Node { api, proxy, cacert, client: builder.build()?, token: None })
    }

    pub fn root_host(&self) -> &str {
        self.api.domain().unwrap_or_default()
    }

    /// The network's root as a browser must name it to reach this node:
    /// the host, and the port where the node's address gives one (a
    /// development chain on a port of its own). What a link to one of the
    /// network's pages is built on; through a proxy socket the address
    /// names no port, and neither does this.
    pub fn root_authority(&self) -> String {
        match self.api.port() {
            Some(port) => format!("{}:{port}", self.root_host()),
            None => self.root_host().to_string(),
        }
    }

    /// `path` on a service's own host.
    pub fn url(&self, service: &str, path: &str) -> Result<Url> {
        let mut url = self.api.clone();
        url.set_host(Some(&format!("{service}.{}", self.root_host())))?;
        Ok(url.join(path)?)
    }

    fn authorized(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.token {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }

    /// The network's chain id, in hex.
    pub async fn chain_id(&self) -> Result<String> {
        let reply = self.client.get(self.url("transact", "/common/chainid")?).send().await?.error_for_status()?;
        Ok(reply.json::<String>().await?.to_ascii_lowercase())
    }

    pub async fn tapos_head(&self) -> Result<TaposHead> {
        let reply = self.client.get(self.url("transact", "/common/tapos/head")?).send().await?.error_for_status()?;
        Ok(reply.json().await?)
    }

    /// A GraphQL query of a service, as the signed-in user. The answer's text.
    pub async fn query(&self, service: &str, content_type: &str, body: Vec<u8>) -> Result<Vec<u8>> {
        Ok(self.read(service, content_type, body).await?.body)
    }

    /// A query's answer with the block it was read at: the node's reply
    /// headers `Psibase-Block` and `Psibase-Block-Id` (a node that does
    /// not send them: none).
    pub async fn read(&self, service: &str, content_type: &str, body: Vec<u8>) -> Result<psibase_client_plugin::stamp::Stamped> {
        // The service's query endpoint: `/graphql` for GraphQL text. The
        // request and the answer are carried as they are.
        let request = self.client.post(self.url(service, "/graphql")?).header("Content-Type", content_type).body(body);
        let reply = self.authorized(request).send().await?;
        let status = reply.status();
        let block = stamp_of(reply.headers());
        let body = reply.bytes().await?.to_vec();
        if !status.is_success() {
            bail!("{service}: query refused ({status}): {}", String::from_utf8_lossy(&body).chars().take(200).collect::<String>());
        }
        Ok(psibase_client_plugin::stamp::Stamped { body, block })
    }

    /// A file of an app's site: the file itself, whatever it was sent as.
    pub async fn fetch(&self, service: &str, path: &str) -> Result<Vec<u8>> {
        let reply = self.authorized(self.client.get(self.url(service, path)?).header("Accept-Encoding", SITE_ENCODINGS)).send().await?;
        if !reply.status().is_success() {
            bail!("{service}{path}: {}", reply.status());
        }
        site_file(service, path, reply).await
    }

    /// An app's file with the tag its site gives it, unless it is still
    /// what `etag` names (the node's 304): then `None`, and nothing was
    /// sent but headers.
    pub async fn fetch_if_changed(&self, service: &str, path: &str, etag: Option<&str>) -> Result<Option<(Vec<u8>, Option<String>)>> {
        let mut request = self.client.get(self.url(service, path)?).header("Accept-Encoding", SITE_ENCODINGS);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        let reply = self.authorized(request).send().await?;
        if reply.status().as_u16() == 304 {
            return Ok(None);
        }
        if !reply.status().is_success() {
            bail!("{service}{path}: {}", reply.status());
        }
        let etag = reply.headers().get("etag").and_then(|value| value.to_str().ok()).map(str::to_string);
        Ok(Some((site_file(service, path, reply).await?, etag)))
    }

    /// A service's schema (its actions with their argument types), as the
    /// `packages` service gives it.
    pub async fn schema(&self, service: &str) -> Result<psibase::ServiceSchema> {
        let request = self.client.get(self.url("packages", &format!("/schema?service={service}"))?);
        let reply = self.authorized(request).send().await?;
        if !reply.status().is_success() {
            bail!("{service}: no schema ({})", reply.status());
        }
        Ok(serde_json::from_str(&reply.text().await?)?)
    }

    /// A guest's token: for nobody in particular, on a node that answers
    /// only whom it can tell apart (the identity gate). The node gives one
    /// to whoever proves a key: a key made here for the occasion and
    /// thrown away (it is nobody's; the user's keys, and the vault, have
    /// no part in it). With it a client that nobody is signed in to is
    /// told of blocks and can read what is public.
    pub async fn guest_login(&self) -> Result<String> {
        use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
        let random = ring::rand::SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random).map_err(|_| anyhow!("making a key"))?;
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, document.as_ref(), &random).map_err(|_| anyhow!("making a key"))?;
        // SubjectPublicKeyInfo of a P-256 key: the header, then the point.
        let mut key = hex_bytes("3059301306072a8648ce3d020106082a8648ce3d030107034200");
        key.extend_from_slice(pair.public_key().as_ref());
        let exp = chrono::Utc::now().timestamp() + 60;
        let message = format!("psibase guest login\n{}\n{exp}", self.root_host());
        // The node takes an s in the lower half of the order only.
        let half = hex_bytes("7fffffff800000007fffffffffffffffde737d56d38bcf4279dce5617e3192a8");
        let signature = loop {
            let signature = pair.sign(&random, message.as_bytes()).map_err(|_| anyhow!("signing"))?;
            if signature.as_ref()[32..] <= half[..] {
                break signature;
            }
        };
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let body = format!(r#"{{"key":"{}","exp":{exp},"sig":"{}"}}"#, hex(&key), hex(signature.as_ref()));
        let reply = self
            .client
            .post(self.url("transact", "/guest-login")?)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .body(body)
            .send()
            .await?;
        if !reply.status().is_success() {
            bail!("no guest token ({}): {}", reply.status(), reply.text().await.unwrap_or_default());
        }
        Ok(reply.json::<LoginReply>().await?.access_token)
    }

    /// Signs in: the node checks a signed `loginSys` that is never
    /// broadcast, and answers with a bearer token.
    ///
    /// A login is good once: the node refuses one it has already exchanged
    /// for a token (`Login already used`). Such a refusal says nothing of
    /// the key: a new login is made and sent, once. Only `Login failed`
    /// says the key is not the account's ([`KEY_REFUSED`] begins that
    /// error and no other); any other refusal is the reply's own text.
    pub async fn login(&self, user: AccountNumber, mut sign: impl FnMut(Transaction) -> Result<Vec<u8>>) -> Result<String> {
        let mut again = true;
        loop {
            let transaction = login_transaction(user, self.root_host(), chrono::Utc::now())?;
            let reply = self
                .client
                .post(self.url("transact", "/login")?)
                .header("Content-Type", "application/octet-stream")
                .header("Accept", "application/json")
                .body(sign(transaction)?)
                .send()
                .await?;
            let status = reply.status();
            if status.is_success() {
                return Ok(reply.json::<LoginReply>().await?.access_token);
            }
            let text = reply.text().await.unwrap_or_default();
            match refusal(&text) {
                Refusal::AlreadyUsed if again => {
                    again = false;
                    // (The next login is of another millisecond: other bytes.)
                    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
                }
                Refusal::NotTheKey => bail!("{KEY_REFUSED} ({status}): {text}"),
                Refusal::AlreadyUsed | Refusal::Other => bail!("the network did not sign in ({status}): {text}"),
            }
        }
    }

    /// Pushes a signed transaction and returns its trace once it is applied,
    /// with what the reply's headers say of blocks (see `Pushed`).
    ///
    /// `after`: the block this client's state is of. The NODE then holds
    /// the transaction, untried, until its head is at that block or later
    /// (gofractally/psibase#2368), so a transaction that depends on what
    /// this client has already seen is not trial-run against an older
    /// head. A node that does not get there in time says so
    /// (`PushReply::NotTried`): nothing was looked at, nothing is applied.
    pub async fn push(&self, signed: Vec<u8>, after: Option<u32>) -> Result<PushReply> {
        let request = self
            .client
            // `wait_for=applied`: answered at once, with the failure of the
            // speculative run or when the transaction is applied. (Without
            // it the node waits for "final", and answers a FAILED
            // transaction only when it has expired.) Whether it stays
            // applied is what the plugin's events and blocks say.
            .post(self.url("transact", &push_path(after))?)
            .header("Content-Type", "application/octet-stream")
            .header("Accept", "application/octet-stream")
            .body(signed);
        let reply = self.authorized(request).send().await?;
        let status = reply.status();
        if !status.is_success() {
            let text = reply.text().await.unwrap_or_default();
            if let Some(words) = not_tried(status.as_u16(), &text) {
                return Ok(PushReply::NotTried(words));
            }
            bail!("the node refused the transaction ({status}): {text}");
        }
        let json = reply.headers().get("Content-Type").map_or(false, |ty| ty == "application/json");
        let (in_block, stamp) = (in_block_of(reply.headers()), stamp_of(reply.headers()));
        let body = reply.bytes().await?;
        let trace = match json {
            true => serde_json::from_slice(&body)?,
            false => psio::from_pssz::<TransactionTrace>(&body).map_err(|e| anyhow!("the transaction's trace: {e}"))?,
        };
        Ok(PushReply::Answered(Pushed { trace, in_block, stamp }))
    }

    /// Whether this client has an account's session at the node (a
    /// token): only for one does a node hold a transaction (`after`).
    pub fn has_session(&self) -> bool {
        self.token.is_some()
    }

    /// Opens the event socket (service `x-events`, path `/subscribe`).
    pub async fn connect_events(&self) -> Result<Socket> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let host = format!("x-events.{}", self.root_host());
        let unix = self.proxy.as_ref().filter(|p| p.scheme() == "unix");
        let tls = self.api.scheme() == "https" && unix.is_none();
        let port = self.api.port_or_known_default().unwrap_or(if tls { 443 } else { 80 });
        let authority = match self.api.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.clone(),
        };
        let request =
            format!("{}://{authority}/subscribe", if tls { "wss" } else { "ws" }).into_client_request()?;
        let stream: Box<dyn Io> = if let Some(proxy) = unix {
            Box::new(tokio::net::UnixStream::connect(proxy.path()).await.context("the node's socket")?)
        } else {
            let address = if is_localhost(&host) { "127.0.0.1".to_string() } else { host.clone() };
            let tcp = tokio::net::TcpStream::connect((address.as_str(), port)).await.context("connecting to the node")?;
            if tls {
                Box::new(self.tls(&host, tcp).await?)
            } else {
                Box::new(tcp)
            }
        };
        let (socket, _) = tokio_tungstenite::client_async(request, stream).await.context("the event socket")?;
        Ok(socket)
    }

    async fn tls(
        &self,
        host: &str,
        tcp: tokio::net::TcpStream,
    ) -> Result<tokio_rustls::client::TlsStream<tokio::net::TcpStream>> {
        use tokio_rustls::rustls::{self, pki_types};
        let mut roots = rustls::RootCertStore::empty();
        for certificate in rustls_native_certs::load_native_certs().certs {
            let _ = roots.add(certificate);
        }
        if let Some(pem) = &self.cacert {
            use pki_types::pem::PemObject;
            for certificate in pki_types::CertificateDer::pem_slice_iter(pem) {
                roots.add(certificate?)?;
            }
        }
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = pki_types::ServerName::try_from(host.to_string())?;
        Ok(tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp).await?)
    }
}

fn hex_bytes(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}

/// The block a push's reply says the transaction is in (`Psibase-In-Block`).
fn in_block_of(headers: &reqwest::header::HeaderMap) -> Option<u32> {
    headers.get("Psibase-In-Block")?.to_str().ok()?.trim().parse().ok()
}

/// The block a reply says it is of (`Psibase-Block`, `Psibase-Block-Id`).
fn stamp_of(headers: &reqwest::header::HeaderMap) -> Option<psibase_client_plugin::stamp::Stamp> {
    let number = headers.get("Psibase-Block")?.to_str().ok()?.trim().parse().ok()?;
    let id = headers.get("Psibase-Block-Id").and_then(|id| id.to_str().ok()).unwrap_or_default().trim().to_string();
    Some(psibase_client_plugin::stamp::Stamp { number, id })
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs.iter().map(|(name, value)| (HeaderName::from_static(name), HeaderValue::from_static(value))).collect()
    }

    #[test]
    fn a_pushs_reply_names_the_transactions_block_only_in_its_own_header() {
        let both = headers(&[("psibase-in-block", "58"), ("psibase-block", "60"), ("psibase-block-id", "ab")]);
        assert_eq!(in_block_of(&both), Some(58));
        assert_eq!(stamp_of(&both).map(|s| (s.number, s.id)), Some((60, "ab".to_string())));
        // The stamp alone: no block of the transaction, and none is made of it.
        let stamp = headers(&[("psibase-block", "60")]);
        assert_eq!(in_block_of(&stamp), None);
        assert_eq!(stamp_of(&stamp).map(|s| s.number), Some(60));
        // Nothing, or what is no number: nothing.
        assert_eq!(in_block_of(&headers(&[])), None);
        assert_eq!(in_block_of(&headers(&[("psibase-in-block", "soon")])), None);
        assert!(stamp_of(&headers(&[])).is_none());
    }

    #[test]
    fn a_push_names_the_block_it_is_to_be_tried_after_only_when_there_is_one() {
        assert_eq!(push_path(None), "/push_transaction?wait_for=applied");
        assert_eq!(push_path(Some(58)), "/push_transaction?wait_for=applied&after=58");
    }

    #[test]
    fn not_tried_is_the_nodes_own_word() {
        // 409 with the node's sentence: its words, once.
        let said = "Not tried: the transaction asked to be tried at or after block 70, and this node's head is at block 68 after 3 s";
        assert_eq!(not_tried(409, said).as_deref(), Some(said));
        // 401 for a push with `after` and no account's session.
        assert!(not_tried(401, "Not tried: the transaction asked to be tried at or after block 70, which is above this node's head").is_some());
        // A 409 in other words, or none, is still "not tried".
        assert_eq!(not_tried(409, "busy").as_deref(), Some("Not tried: busy"));
        assert!(not_tried(409, "").unwrap().starts_with("Not tried"));
        // Any other refusal is not: it is reported as it always was.
        assert_eq!(not_tried(401, "the token has expired"), None);
        assert_eq!(not_tried(500, "transaction has expired"), None);
        assert_eq!(not_tried(400, "The after parameter of push_transaction is a block number."), None);
    }

    /// The sentences of the service itself, read from its source: the
    /// first string of each `std::string notTried…(…)` in RTransact.cpp
    /// (the whole literal, adjacent pieces joined, `{}` left as written).
    fn the_services_not_tried_sentences() -> Vec<(String, String)> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages/system/Transact/src/RTransact.cpp");
        let source = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut found = Vec::new();
        let mut rest = source.as_str();
        while let Some(at) = rest.find("std::string notTried") {
            rest = &rest[at + "std::string ".len()..];
            let name = rest[..rest.find('(').unwrap()].to_string();
            let body = &rest[..rest.find("\n   }").expect("the function's end")];
            // Adjacent string literals, joined as the compiler joins them.
            let mut sentence = String::new();
            let mut pieces = body[body.find("std::format(").expect("a format string")..].split('"');
            pieces.next();
            while let Some(piece) = pieces.next() {
                sentence.push_str(piece);
                match pieces.next() {
                    Some(between) if between.trim().is_empty() => continue,
                    _ => break,
                }
            }
            found.push((name, sentence));
        }
        found
    }

    #[test]
    fn the_nodes_not_tried_sentences_are_the_ones_read_here() {
        let sentences = the_services_not_tried_sentences();
        let mut names: Vec<&str> = sentences.iter().map(|(name, _)| name.as_str()).collect();
        names.sort();
        // All of them, by name: one more, or one fewer, is looked at by a person.
        assert_eq!(
            names,
            ["notTriedFull", "notTriedGivenUp", "notTriedLate", "notTriedNoSession", "notTriedTooFar", "notTriedTooLarge", "notTriedTooMany"]
        );
        for (name, sentence) in &sentences {
            assert!(sentence.ends_with('.') && sentence.len() > 40, "{name}: not read whole: {sentence:?}");
            // Under a status that by itself says nothing here (400): the words alone decide.
            assert_eq!(not_tried(400, sentence).as_deref(), Some(sentence.as_str()), "{name}");
        }
        // And a 409 of that service is never anything else: each line that
        // answers `conflict` answers with one of these sentences.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages/system/Transact/src/RTransact.cpp");
        let source = std::fs::read_to_string(path).unwrap();
        let conflicts: Vec<&str> = source.lines().filter(|line| line.contains("HttpStatus::conflict")).collect();
        assert!(!conflicts.is_empty());
        for line in conflicts {
            assert!(line.contains("notTried"), "a 409 that is not \"not tried\": {line}");
        }
    }

    /// A node that answers every push with `status` and `body`, and keeps
    /// the request line of each: how often it was pushed to, and where.
    async fn node_answering(status: &'static str, body: &'static str) -> (Node, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let lines = seen.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { return };
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                // The head, then as many bytes as it says the body has.
                loop {
                    let n = socket.read(&mut buffer).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&request).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let length: usize = text[..end]
                            .lines()
                            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0)))
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&request).to_string();
                lines.lock().unwrap().push(text.lines().next().unwrap_or_default().to_string());
                let reply = format!("HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        (Node::new(&format!("http://psibase.localhost:{port}/"), None, None, false).unwrap(), seen)
    }

    #[tokio::test]
    async fn a_push_the_node_did_not_try_is_said_in_its_words_and_sent_once() {
        let said = "Not tried: the transaction asked to be tried at or after block 70, and this node's head is at block 68 after 3 s";
        let (node, seen) = node_answering("409 Conflict", said).await;
        match node.push(vec![1, 2, 3], Some(70)).await.unwrap() {
            PushReply::NotTried(words) => assert_eq!(words, said),
            PushReply::Answered(_) => panic!("a 409 is not an answer about the transaction"),
        }
        assert_eq!(*seen.lock().unwrap(), ["POST /push_transaction?wait_for=applied&after=70 HTTP/1.1"]);
    }

    #[tokio::test]
    async fn a_push_with_no_block_to_wait_for_names_none_and_a_refusal_stays_a_refusal() {
        let (node, seen) = node_answering("500 Internal Server Error", "transaction has expired").await;
        let error = match node.push(vec![1, 2, 3], None).await {
            Err(error) => format!("{error:#}"),
            Ok(_) => panic!("a 500 is an error"),
        };
        assert!(error.contains("transaction has expired"), "{error}");
        assert_eq!(*seen.lock().unwrap(), ["POST /push_transaction?wait_for=applied HTTP/1.1"]);
    }
}

#[cfg(test)]
mod login_tests {
    use super::*;

    #[test]
    fn a_refusal_of_the_login_says_which_it_is() {
        assert_eq!(refusal("Login failed"), Refusal::NotTheKey);
        assert_eq!(refusal(r#"{"message":"Login failed"}"#), Refusal::NotTheKey);
        assert_eq!(refusal("Login already used"), Refusal::AlreadyUsed);
        for other in ["", "Login expired", "service unavailable", "<html>502</html>"] {
            assert_eq!(refusal(other), Refusal::Other, "{other:?}");
        }
    }

    #[test]
    fn two_logins_of_one_account_made_in_the_same_second_are_not_the_same_bytes() {
        use chrono::TimeZone;
        let user = AccountNumber::from_exact("alice").unwrap();
        let second = chrono::Utc.timestamp_opt(1_800_000_000, 0).unwrap();
        let at = |ms: i64| login_transaction(user, "net.example", second + chrono::Duration::milliseconds(ms)).unwrap();
        let (first, later) = (at(3), at(4));
        assert_eq!(psio::to_pssz(&first.tapos.expiration), psio::to_pssz(&later.tapos.expiration), "the same second");
        assert_ne!(first.tapos.refBlockSuffix, later.tapos.refBlockSuffix);
        assert_ne!(psio::to_pssz(&first), psio::to_pssz(&later));
        // Made at the same instant it is the same login: what was signed is what is sent.
        assert_eq!(psio::to_pssz(&at(3)), psio::to_pssz(&first));
        assert_eq!(first.tapos.flags, Tapos::DO_NOT_BROADCAST_FLAG);
    }
}
