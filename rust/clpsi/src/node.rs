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

    /// A file of an app's site.
    pub async fn fetch(&self, service: &str, path: &str) -> Result<Vec<u8>> {
        let reply = self.authorized(self.client.get(self.url(service, path)?)).send().await?;
        if !reply.status().is_success() {
            bail!("{service}{path}: {}", reply.status());
        }
        Ok(reply.bytes().await?.to_vec())
    }

    /// An app's file with the tag its site gives it, unless it is still
    /// what `etag` names (the node's 304): then `None`, and nothing was
    /// sent but headers.
    pub async fn fetch_if_changed(&self, service: &str, path: &str, etag: Option<&str>) -> Result<Option<(Vec<u8>, Option<String>)>> {
        let mut request = self.client.get(self.url(service, path)?);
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
        Ok(Some((reply.bytes().await?.to_vec(), etag)))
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
    pub async fn login(&self, user: AccountNumber, sign: impl FnOnce(Transaction) -> Result<Vec<u8>>) -> Result<String> {
        let expiration = TimePointSec::from_chrono_floor(chrono::Utc::now() + chrono::Duration::seconds(10))
            .ok_or_else(|| anyhow!("the clock is out of range"))?;
        let transaction = Transaction {
            tapos: Tapos { expiration, refBlockSuffix: 0, flags: Tapos::DO_NOT_BROADCAST_FLAG, refBlockIndex: 0 },
            actions: vec![psibase::login_action(user, psibase::services::transact::SERVICE, self.root_host())],
            claims: vec![],
        };
        let reply = self
            .client
            .post(self.url("transact", "/login")?)
            .header("Content-Type", "application/octet-stream")
            .header("Accept", "application/json")
            .body(sign(transaction)?)
            .send()
            .await?;
        let status = reply.status();
        if !status.is_success() {
            bail!("sign-in refused ({status}): {}", reply.text().await.unwrap_or_default());
        }
        Ok(reply.json::<LoginReply>().await?.access_token)
    }

    /// Pushes a signed transaction and returns its trace once it is applied,
    /// with what the reply's headers say of blocks (see `Pushed`).
    pub async fn push(&self, signed: Vec<u8>) -> Result<Pushed> {
        let request = self
            .client
            // `wait_for=applied`: answered at once, with the failure of the
            // speculative run or when the transaction is applied. (Without
            // it the node waits for "final", and answers a FAILED
            // transaction only when it has expired.) Whether it stays
            // applied is what the plugin's events and blocks say.
            .post(self.url("transact", "/push_transaction?wait_for=applied")?)
            .header("Content-Type", "application/octet-stream")
            .header("Accept", "application/octet-stream")
            .body(signed);
        let reply = self.authorized(request).send().await?;
        let status = reply.status();
        if !status.is_success() {
            bail!("the node refused the transaction ({status}): {}", reply.text().await.unwrap_or_default());
        }
        let json = reply.headers().get("Content-Type").map_or(false, |ty| ty == "application/json");
        let (in_block, stamp) = (in_block_of(reply.headers()), stamp_of(reply.headers()));
        let body = reply.bytes().await?;
        let trace = match json {
            true => serde_json::from_slice(&body)?,
            false => psio::from_pssz::<TransactionTrace>(&body).map_err(|e| anyhow!("the transaction's trace: {e}"))?,
        };
        Ok(Pushed { trace, in_block, stamp })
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
}
