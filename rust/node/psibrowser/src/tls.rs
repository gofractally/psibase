//! HTTPS on loopback, with a certificate of this program's own.
//!
//! The web view will not keep a `Secure` cookie from a page it loaded over
//! plain HTTP, `localhost` or not, and the supervisor keeps the device's
//! client key and its sessions in such cookies there. So the window is
//! served over TLS: the node listens on an `https://` endpoint with a
//! certificate and key it is given as files (`tls-cert`, `tls-key`), and
//! these are they.
//!
//! The certificate is made here, on first use, for the network's local
//! name and its subdomains, and kept (with its key, readable by the user
//! only) in the browser's data directory. Nothing else trusts it: the
//! window accepts exactly this certificate, for exactly this node
//! (`trust`), and the system's trust settings are not touched.

use std::path::{Path, PathBuf};

/// The certificate (DER, for the window to recognise it by) and where the
/// node reads it and its key from (PEM: `tls-cert`, `tls-key`).
pub struct Identity {
    pub certificate: Vec<u8>,
    pub certificate_file: PathBuf,
    pub key_file: PathBuf,
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(bytes)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The identity kept in `dir` for `host` (and `*.host`), made on first use.
pub fn identity(dir: &Path, host: &str) -> Result<Identity, String> {
    let dir = dir.join("tls");
    let (der, certificate_file, key_file, host_file) = (
        dir.join("certificate.der"),
        dir.join("certificate.pem"),
        dir.join("key.pem"),
        dir.join("host"),
    );
    if let (Ok(certificate), true, true, Ok(kept)) = (
        std::fs::read(&der),
        certificate_file.is_file(),
        key_file.is_file(),
        std::fs::read_to_string(&host_file),
    ) {
        if kept == host {
            return Ok(Identity {
                certificate,
                certificate_file,
                key_file,
            });
        }
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let made = rcgen::generate_simple_self_signed(vec![host.to_string(), format!("*.{host}")])
        .map_err(|e| e.to_string())?;
    let certificate = made.cert.der().to_vec();
    write_private(&key_file, made.signing_key.serialize_pem().as_bytes())?;
    write_private(&certificate_file, made.cert.pem().as_bytes())?;
    write_private(&der, &certificate)?;
    write_private(&host_file, host.as_bytes())?;
    Ok(Identity {
        certificate,
        certificate_file,
        key_file,
    })
}

#[cfg(target_os = "macos")]
mod macos {
    //! The window's trust in the certificate: the navigation delegate's
    //! answer to the server's challenge.

    use objc2::ffi;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{class, msg_send, sel};
    use objc2_foundation::NSString;
    use std::ffi::c_void;
    use std::sync::OnceLock;

    /// The one server the window trusts beyond the system's own judgment.
    struct Pinned {
        certificate: Vec<u8>,
        host: String,
        port: i64,
        trace: bool,
    }

    static PINNED: OnceLock<Pinned> = OnceLock::new();

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        fn SecTrustCopyCertificateChain(trust: *const c_void) -> *const c_void;
        fn SecCertificateCopyData(certificate: *const c_void) -> *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
        fn CFDataGetLength(data: *const c_void) -> isize;
        fn CFRelease(object: *const c_void);
    }

    /// The server's own certificate (the first of its chain), DER.
    unsafe fn leaf(trust: *const c_void) -> Option<Vec<u8>> {
        let chain = SecTrustCopyCertificateChain(trust);
        if chain.is_null() {
            return None;
        }
        let mut found = None;
        if CFArrayGetCount(chain) >= 1 {
            let data = SecCertificateCopyData(CFArrayGetValueAtIndex(chain, 0));
            if !data.is_null() {
                found = Some(
                    std::slice::from_raw_parts(
                        CFDataGetBytePtr(data),
                        CFDataGetLength(data) as usize,
                    )
                    .to_vec(),
                );
                CFRelease(data);
            }
        }
        CFRelease(chain);
        found
    }

    fn is_or_is_under(name: &str, parent: &str) -> bool {
        name == parent
            || name
                .strip_suffix(parent)
                .is_some_and(|rest| rest.ends_with('.') && rest.len() > 1)
    }

    /// Whether this challenge is this node's server showing the pinned certificate.
    unsafe fn is_ours(challenge: *mut AnyObject) -> Option<*const c_void> {
        let pinned = PINNED.get()?;
        let space: *mut AnyObject = msg_send![challenge, protectionSpace];
        let method: *mut NSString = msg_send![space, authenticationMethod];
        if method.as_ref()?.to_string() != "NSURLAuthenticationMethodServerTrust" {
            return None;
        }
        let host: *mut NSString = msg_send![space, host];
        let port: isize = msg_send![space, port];
        let host = host.as_ref()?.to_string().to_ascii_lowercase();
        if !is_or_is_under(&host, &pinned.host) || port as i64 != pinned.port {
            return None;
        }
        let trust: *const c_void = msg_send![space, serverTrust];
        if trust.is_null() || leaf(trust)? != pinned.certificate {
            return None;
        }
        Some(trust)
    }

    /// `- (void)webView:didReceiveAuthenticationChallenge:completionHandler:`
    extern "C-unwind" fn challenged(
        _this: &AnyObject,
        _cmd: Sel,
        _webview: *mut AnyObject,
        challenge: *mut AnyObject,
        handler: &block2::DynBlock<dyn Fn(isize, *mut AnyObject)>,
    ) {
        // SAFETY: messages these objects answer; `trust` is the challenge's
        // own and lives as long as it does.
        unsafe {
            match is_ours(challenge) {
                Some(trust) => {
                    if PINNED.get().is_some_and(|p| p.trace) {
                        eprintln!("psibrowser: the web view was shown this node's certificate, and took it");
                    }
                    let credential: *mut AnyObject =
                        msg_send![class!(NSURLCredential), credentialForTrust: trust];
                    // NSURLSessionAuthChallengeUseCredential
                    handler.call((0, credential));
                }
                // NSURLSessionAuthChallengePerformDefaultHandling: every
                // other server is judged as the system judges it.
                None => handler.call((1, std::ptr::null_mut())),
            }
        }
    }

    /// Makes the window (a `WKWebView`) accept `certificate`, and only it,
    /// from `host` and its subdomains on `port`. Returns whether its
    /// delegate now answers the challenge.
    pub fn trust(
        webview: &AnyObject,
        certificate: Vec<u8>,
        host: &str,
        port: u16,
        trace: bool,
    ) -> bool {
        let _ = PINNED.set(Pinned {
            certificate,
            host: host.to_ascii_lowercase(),
            port: i64::from(port),
            trace,
        });
        // SAFETY: as webcrypto.rs's `install`.
        unsafe {
            let delegate: *mut AnyObject = msg_send![webview, navigationDelegate];
            let Some(delegate) = delegate.as_ref() else {
                return false;
            };
            let class = (delegate.class() as *const AnyClass).cast_mut();
            let imp: Imp = std::mem::transmute(challenged as extern "C-unwind" fn(_, _, _, _, _));
            let selector = sel!(webView:didReceiveAuthenticationChallenge:completionHandler:);
            ffi::class_addMethod(class, selector, imp, c"v@:@@@?".as_ptr());
            let none: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![webview, setNavigationDelegate: none];
            let _: () = msg_send![webview, setNavigationDelegate: delegate];
            msg_send![delegate, respondsToSelector: selector]
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::trust;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_is_made_once_per_host() {
        let dir = std::env::temp_dir().join(format!("psibrowser-tls-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = identity(&dir, "psibase.localhost").unwrap();
        assert_eq!(
            identity(&dir, "psibase.localhost").unwrap().certificate,
            first.certificate
        );
        assert!(std::fs::read_to_string(&first.certificate_file)
            .unwrap()
            .starts_with("-----BEGIN CERTIFICATE-----"));
        assert!(std::fs::read_to_string(&first.key_file)
            .unwrap()
            .contains("PRIVATE KEY-----"));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&first.key_file)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_ne!(
            identity(&dir, "other.localhost").unwrap().certificate,
            first.certificate,
            "another name, another certificate"
        );
        for name in ["certificate.der", "certificate.pem", "key.pem", "host"] {
            std::fs::remove_file(dir.join("tls").join(name)).unwrap();
        }
        std::fs::remove_dir(dir.join("tls")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
