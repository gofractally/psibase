//! TLS for the listeners (`tls_http_session.{hpp,cpp}`, and the
//! `boost::asio::ssl::context` that `programs/psinode/main.cpp` makes from
//! `tls-cert` and `tls-key`): rustls with the `ring` provider. The node
//! links no OpenSSL.
//!
//! What the C++ context is, and what this one is:
//!
//! * `ssl::context::tlsv13`: TLS 1.3 and nothing else. The same.
//! * No ALPN: the C++ sets no protocol list, and serves HTTP/1.1. The same
//!   (a client that offers `h2` and `http/1.1` gets no protocol named and
//!   speaks HTTP/1.1).
//! * No client certificate is asked for (the C++ never calls
//!   `set_verify_mode` on the accepting side). The same.
//! * `use_certificate_chain_file(tls-cert)`: the first certificate of the
//!   file is the server's, the rest is its chain. The same.
//! * `use_private_key_file(tls-key, pem)`: the first private key of the
//!   file (PKCS #8, PKCS #1 or SEC 1), which must be the certificate's;
//!   OpenSSL refuses a key that is another certificate's, and so does this.
//!
//! A file that cannot be read, has nothing in it, or does not fit stops the
//! node before it listens. The message starts with the name of the C++
//! call that fails there (`use_certificate_chain_file`,
//! `use_private_key_file`); the rest is this library's text, not
//! OpenSSL's.
//!
//! A connection whose handshake fails (a client that speaks plain HTTP to
//! the port, TLS 1.2 only, or nothing at all) is closed without an HTTP
//! reply, as `tls_http_session::run` drops it. rustls sends a TLS alert
//! first where the protocol has one.

use crate::server::{BoxStream, TlsAcceptor};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
/// The TLS library, for the tests of the crates that serve with this one.
pub use tokio_rustls::rustls;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};

/// The accepting side of the node's TLS context.
pub struct Acceptor {
    inner: tokio_rustls::TlsAcceptor,
}

impl Acceptor {
    /// C++ `sslContext.use_certificate_chain_file(tls_cert);
    /// sslContext.use_private_key_file(tls_key, pem);`
    pub fn from_pem_files(certificate: &Path, key: &Path) -> Result<Arc<Acceptor>, String> {
        let chain_error = |e: &dyn std::fmt::Display| {
            format!("use_certificate_chain_file: {}: {e}", certificate.display())
        };
        let key_error =
            |e: &dyn std::fmt::Display| format!("use_private_key_file: {}: {e}", key.display());
        let chain: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(certificate)
            .and_then(|certs| certs.collect())
            .map_err(|e| chain_error(&pem_text(e)))?;
        if chain.is_empty() {
            return Err(chain_error(&"no certificate in the file"));
        }
        let key_der = PrivateKeyDer::from_pem_file(key).map_err(|e| key_error(&pem_text(e)))?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let certified = rustls::sign::CertifiedKey::from_der(chain, key_der, &provider)
            .map_err(|e| key_error(&e))?;
        // `from_der` lets a key through when it cannot tell (a key type
        // that does not give its public half); one that is known to be
        // another certificate's is refused there.
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|e| chain_error(&e))?
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(rustls::sign::SingleCertAndKey::from(certified)));
        Ok(Arc::new(Acceptor {
            inner: tokio_rustls::TlsAcceptor::from(Arc::new(config)),
        }))
    }
}

fn pem_text(e: rustls::pki_types::pem::Error) -> String {
    use rustls::pki_types::pem::Error as E;
    match e {
        E::Io(e) => e.to_string(),
        E::NoItemsFound => "nothing of the expected kind in the file".to_string(),
        other => other.to_string(),
    }
}

impl TlsAcceptor for Acceptor {
    fn accept(
        &self,
        stream: tokio::net::TcpStream,
    ) -> Pin<Box<dyn Future<Output = std::io::Result<BoxStream>> + Send + '_>> {
        let accept = self.inner.accept(stream);
        Box::pin(async move { Ok(Box::new(accept.await?) as BoxStream) })
    }
}

/// The connecting side: TLS for the requests the node makes for a
/// node-local service (`socketOpen` with `tls`; C++ `dispatch_tls` in
/// `send_request.cpp`, on the same `ssl::context` as the listeners).
///
/// What the C++ does, and what this does:
///
/// * Whom it trusts: the certificates of the `tls-trustfile` files and
///   nobody else; with no such file, the system's store
///   (`load_verify_file` / `set_default_verify_paths`). The same.
/// * `verify_peer` with `host_name_verification(host)`: the server's
///   certificate must chain to a trusted one and be for the request's
///   host (without its port), also when the request names an address to
///   connect to. The same.
/// * `SSL_set_tlsext_host_name(host)`: the name is sent (SNI). The same
///   (rustls sends no name that is an IP address, as the standard says).
/// * TLS 1.3 only. HERE ALSO 1.2: the hosts a service calls are other
///   people's (an OAuth provider), and some speak nothing newer.
///
/// * The host is looked for in the certificate's subjectAltName only.
///   OpenSSL also accepts a certificate that has no such extension and
///   names the host as its common name; this does not (nor does a
///   browser, and no public authority issues such a certificate).
///
/// There is no way to turn the check off, and no step back to a plain
/// connection.
pub struct Connector {
    inner: tokio_rustls::TlsConnector,
}

impl Connector {
    /// `trustfiles`: the `tls-trustfile` options. A file that cannot be
    /// used is an error that says which (C++: the node does not start).
    pub fn new(trustfiles: &[std::path::PathBuf]) -> Result<Arc<Connector>, String> {
        let mut roots = rustls::RootCertStore::empty();
        if trustfiles.is_empty() {
            let found = rustls_native_certs::load_native_certs();
            // (a certificate of the store that this library cannot read is
            // one it does not trust; the others are used)
            let (added, _ignored) = roots.add_parsable_certificates(found.certs);
            if added == 0 {
                let why = found
                    .errors
                    .first()
                    .map(|e| format!(": {e}"))
                    .unwrap_or_default();
                return Err(format!(
                    "set_default_verify_paths: the system has no trusted certificate this node can read{why}"
                ));
            }
        } else {
            for file in trustfiles {
                let error = |e: &dyn std::fmt::Display| {
                    format!("load_verify_file: {}: {e}", file.display())
                };
                let certificates: Vec<CertificateDer<'static>> =
                    CertificateDer::pem_file_iter(file)
                        .and_then(|certs| certs.collect())
                        .map_err(|e| error(&pem_text(e)))?;
                if certificates.is_empty() {
                    return Err(error(&"no certificate in the file"));
                }
                for certificate in certificates {
                    roots.add(certificate).map_err(|e| error(&e))?;
                }
            }
        }
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .map_err(|e| format!("TLS: {e}"))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Arc::new(Connector {
            inner: tokio_rustls::TlsConnector::from(Arc::new(config)),
        }))
    }

    /// The handshake on a connection that was made, with a server that
    /// must prove to be `server_name` (a host name or an address as text,
    /// no port).
    pub async fn connect(
        &self,
        server_name: &str,
        stream: tokio::net::TcpStream,
    ) -> Result<BoxStream, String> {
        let name = rustls::pki_types::ServerName::try_from(server_name.to_string())
            .map_err(|_| format!("TLS: '{server_name}' is not a name a certificate can be for"))?;
        match self.inner.connect(name, stream).await {
            Ok(stream) => Ok(Box::new(stream) as BoxStream),
            Err(e) => Err(format!(
                "TLS handshake with {server_name} failed: {}",
                handshake_text(&e)
            )),
        }
    }
}

/// Why a handshake failed, from the TLS library's error where there is one
/// (an I/O error that wraps it says only "invalid data" by itself).
fn handshake_text(e: &std::io::Error) -> String {
    match e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<rustls::Error>())
    {
        Some(tls) => tls.to_string(),
        None => e.to_string(),
    }
}
