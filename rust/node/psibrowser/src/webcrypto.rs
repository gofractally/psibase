//! The web view's WebCrypto master key, from this program.
//!
//! When a page stores a `CryptoKey` (the supervisor keeps its client key
//! that way), WebKit wraps it under a master key of the application, which
//! it keeps in the user's login keychain as "<app> WebCrypto Master Key".
//! The keychain knows an unsigned program by its bytes, so every rebuild of
//! this one is a stranger to the item an earlier build made: the user is
//! asked for access at each start, and a no leaves pages unable to keep
//! keys at all.
//!
//! WebKit asks its navigation delegate for the key first
//! (`_webCryptoMasterKeyForWebView:`, an interface of WebKit's that is not
//! public). This gives it one: 16 random bytes kept in the browser's data
//! directory, readable by the user only.
//!
//! BEFORE THIS IS SHIPPED: the file is the key in the clear. A program
//! that is signed is known to the keychain by its signature, so WebKit's
//! own keychain item then works without a question and this can go; or the
//! key this hands out can come from the keychain or the Secure Enclave
//! under the program's own signature. One of the two, not the file.
//! (README.md, "Before this is shipped".)

use std::path::Path;

/// The length WebKit uses for the key it makes itself.
const KEY_BYTES: usize = 16;

/// The key in `dir`, made on first use.
pub fn master_key(dir: &Path) -> Result<Vec<u8>, String> {
    let path = dir.join("webcrypto-master-key");
    if let Ok(key) = std::fs::read(&path) {
        if key.len() == KEY_BYTES {
            return Ok(key);
        }
        return Err(format!("{} is not a {KEY_BYTES}-byte key", path.display()));
    }
    use rand_core::RngCore;
    let mut key = vec![0u8; KEY_BYTES];
    rand_core::OsRng.fill_bytes(&mut key);
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(&key)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(key)
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::ffi;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{msg_send, sel};
    use objc2_foundation::NSData;
    use std::sync::OnceLock;

    static KEY: OnceLock<Vec<u8>> = OnceLock::new();
    static TRACE: OnceLock<bool> = OnceLock::new();

    fn key_data() -> Retained<NSData> {
        if *TRACE.get().unwrap_or(&false) {
            eprintln!("psibrowser: the web view asked for its WebCrypto master key");
        }
        NSData::with_bytes(KEY.get().map(Vec::as_slice).unwrap_or(&[]))
    }

    /// `- (NSData *)_webCryptoMasterKeyForWebView:(WKWebView *)webView`
    extern "C-unwind" fn master_key(
        _this: &AnyObject,
        _cmd: Sel,
        _webview: *mut AnyObject,
    ) -> *mut NSData {
        Retained::autorelease_return(key_data())
    }

    /// `- (void)_webCryptoMasterKeyForWebView:(WKWebView *)webView completionHandler:(void (^)(NSData *))handler`
    extern "C-unwind" fn master_key_then(
        _this: &AnyObject,
        _cmd: Sel,
        _webview: *mut AnyObject,
        handler: &block2::DynBlock<dyn Fn(*mut NSData)>,
    ) {
        let data = key_data();
        handler.call((Retained::as_ptr(&data).cast_mut(),));
    }

    /// Makes the navigation delegate of `webview` (a `WKWebView`) answer
    /// WebKit's question with `key`. Returns whether it now does.
    pub fn install(webview: &AnyObject, key: Vec<u8>, trace: bool) -> bool {
        let _ = KEY.set(key);
        let _ = TRACE.set(trace);
        // SAFETY: messages a WKWebView answers; the methods added have the
        // signatures their type strings say; the delegate outlives the
        // call (the web view's owner holds it).
        unsafe {
            let delegate: *mut AnyObject = msg_send![webview, navigationDelegate];
            let Some(delegate) = delegate.as_ref() else {
                return false;
            };
            let class: &AnyClass = delegate.class();
            let class = (class as *const AnyClass).cast_mut();
            let plain: Imp = std::mem::transmute(master_key as extern "C-unwind" fn(_, _, _) -> _);
            let then: Imp =
                std::mem::transmute(master_key_then as extern "C-unwind" fn(_, _, _, _));
            ffi::class_addMethod(
                class,
                sel!(_webCryptoMasterKeyForWebView:),
                plain,
                c"@@:@".as_ptr(),
            );
            ffi::class_addMethod(
                class,
                sel!(_webCryptoMasterKeyForWebView:completionHandler:),
                then,
                c"v@:@@?".as_ptr(),
            );
            // WebKit notes what a delegate answers when it is set: set it again.
            let none: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![webview, setNavigationDelegate: none];
            let _: () = msg_send![webview, setNavigationDelegate: delegate];
            let answers: bool =
                msg_send![delegate, respondsToSelector: sel!(_webCryptoMasterKeyForWebView:)];
            answers
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::install;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_made_once_and_kept_for_the_user_only() {
        let dir = std::env::temp_dir().join(format!("psibrowser-webcrypto-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = master_key(&dir).unwrap();
        assert_eq!(first.len(), KEY_BYTES);
        assert_eq!(master_key(&dir).unwrap(), first);
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join("webcrypto-master-key"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::write(dir.join("webcrypto-master-key"), b"short").unwrap();
        assert!(master_key(&dir).is_err());
        std::fs::remove_file(dir.join("webcrypto-master-key")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
