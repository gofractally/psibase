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
