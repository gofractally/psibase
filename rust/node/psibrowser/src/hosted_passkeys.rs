//! Only a hosted network's top-level Vault can use PsiDE's passkey adapter.
use crate::{
    passkeys::{self, Asker, Credential, Origin, Refusal, Store},
    Msg,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand_core::{OsRng, RngCore};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewBuilder};

const SHIM: &str = include_str!("webauthn.js");
const MAX_BODY: usize = 256 * 1024;

fn vault(authority: &str) -> Option<Origin> {
    let (root, port) = match authority.split_once(':') {
        None => (authority, String::new()),
        Some((root, s)) => {
            let port = s.parse::<u16>().ok()?;
            if port == 0 || port.to_string() != s {
                return None;
            }
            (
                root,
                if port == 443 {
                    String::new()
                } else {
                    format!(":{port}")
                },
            )
        }
    };
    if root.len() > 247
        || root.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
    {
        return None;
    }
    let host = format!("vault.{root}");
    Some(Origin {
        origin: format!("https://{host}{port}"),
        host,
        network: root.into(),
    })
}

fn exact(url: &str, origin: &str) -> bool {
    url.strip_prefix(origin).is_some_and(|suffix| {
        (suffix.is_empty() || suffix.starts_with(['/', '?', '#']))
            && !suffix.contains('\\')
            && !suffix.bytes().any(|c| c.is_ascii_control())
    })
}

// Keep the actual RP used in the WebAuthn response unchanged. The existing
// Keychain service receives an account distinct from every bare RP and
// from every other canonical hosted origin, including non-default ports.
struct Scoped<S> {
    inner: S,
    origin: String,
}
impl<S> Scoped<S> {
    fn account(&self, rp: &str) -> String {
        format!("pside/hosted/v1/{}/rp/{rp}", self.origin)
    }
}
impl<S: Store> Store for Scoped<S> {
    fn load(&self, rp: &str) -> Result<Vec<Credential>, String> {
        self.inner.load(&self.account(rp))
    }
    fn save(&self, rp: &str, credentials: &[Credential]) -> Result<(), String> {
        self.inner.save(&self.account(rp), credentials)
    }
}

#[cfg(target_os = "macos")]
struct Confirm(String);
#[cfg(target_os = "macos")]
impl Asker for Confirm {
    fn confirm(&self, reason: &str) -> bool {
        passkeys::macos::System.confirm(&format!("{reason} ({})", self.0))
    }
    fn choose(&self, prompt: &str, names: &[String]) -> Option<usize> {
        passkeys::macos::System.choose(&format!("{prompt} ({})", self.0), names)
    }
}

struct Permit(Arc<AtomicBool>);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
struct Destination {
    vault: Origin,
    document: String,
    id: String,
    _permit: Permit,
}
pub struct Request {
    to: Destination,
    op: String,
    payload: Value,
}
pub struct Reply {
    to: Destination,
    result: Result<Value, Refusal>,
}

// Only the main-frame initializer holds the per-view capability. Bind the
// original IPC function before page code runs. A separate document nonce
// invalidates replies after a reload at the very same address.
fn script(origin: &str, channel: &str) -> String {
    let shim=SHIM.replacen("window.ipc.postMessage(", "sendToPsiDE(",1)
        .replacen("var id = nonce();", "if (Object.keys(pending).length) return reject(new DOMException('A passkey request is pending.', 'InvalidStateError')); var id = nonce();",1);
    format!(
        r#"(() => {{
        if (window !== window.top || location.origin !== {origin} || !window.ipc) return;
        const post = window.ipc.postMessage.bind(window.ipc);
        const doc = Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, '0')).join('');
        Object.defineProperty(window, '__psideVaultDoc', {{value:doc}});
        const sendToPsiDE = text => post({channel} + ':' + doc + ':' + text);
        {shim}
    }})();"#,
        origin = json!(origin),
        channel = json!(channel)
    )
}

fn parse(
    vault: &Origin,
    frame: &str,
    channel: &str,
    body: &str,
    pending: &Arc<AtomicBool>,
) -> Option<Request> {
    if body.len() > MAX_BODY || !exact(frame, &vault.origin) {
        return None;
    }
    let (token, body) = body.split_once(':')?;
    let (doc, body) = body.split_once(':')?;
    if token != channel || doc.len() != 32 || !doc.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    pending
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .ok()?;
    let permit = Permit(pending.clone());
    let mut value: Value = serde_json::from_str(body).ok()?;
    let id = value.get("id")?.as_str()?;
    let op = value.get("op")?.as_str()?;
    if value.get("psibrowser")?.as_str()? != "webauthn"
        || !matches!(op, "get" | "create" | "relabel" | "forget")
        || !value.get("payload")?.is_object()
        || id.is_empty()
        || id.len() > 96
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
    {
        return None;
    }
    Some(Request {
        to: Destination {
            vault: vault.clone(),
            document: doc.into(),
            id: id.into(),
            _permit: permit,
        },
        op: op.into(),
        payload: value["payload"].take(),
    })
}

pub fn configure(
    builder: WebViewBuilder<'static>,
    proxy: EventLoopProxy<Msg>,
    authority: &str,
) -> WebViewBuilder<'static> {
    let Some(vault) = vault(authority) else {
        return builder;
    };
    let mut random = [0u8; 32];
    OsRng.fill_bytes(&mut random);
    let channel = URL_SAFE_NO_PAD.encode(random);
    let pending = Arc::new(AtomicBool::new(false));
    builder
        .with_initialization_script_for_main_only(script(&vault.origin, &channel), true)
        .with_ipc_handler(move |msg| {
            if let Some(call) = parse(
                &vault,
                &msg.uri().to_string(),
                &channel,
                msg.body(),
                &pending,
            ) {
                let _ = proxy.send_event(Msg::Passkey(call));
            }
        })
}

fn denied() -> Refusal {
    Refusal {
        name: "NotAllowedError",
        message: "The passkey request was not completed.".into(),
    }
}
#[cfg(target_os = "macos")]
fn authenticate(call: &Request) -> Result<Value, Refusal> {
    let vault = &call.to.vault;
    let auth = passkeys::Authenticator {
        store: Box::new(Scoped {
            inner: passkeys::macos::Keychain,
            origin: vault.origin.clone(),
        }),
        asker: Box::new(Confirm(vault.origin.clone())),
    };
    // Create and get require System confirmation in the shared authenticator.
    // Passkey management signals normally skip it, so ask explicitly.
    let action = match call.op.as_str() {
        "forget" => Some("remove a saved passkey"),
        "relabel" => Some("change a saved passkey's label"),
        _ => None,
    };
    if action.is_some_and(|reason| !auth.asker.confirm(reason)) {
        return Err(denied());
    }
    auth.handle(vault, &call.op, &call.payload)
}
#[cfg(not(target_os = "macos"))]
fn authenticate(_: &Request) -> Result<Value, Refusal> {
    Err(denied())
}

fn current(view: &WebView, to: &Destination) -> bool {
    view.url().is_ok_and(|url| exact(&url, &to.vault.origin))
}

pub fn handle(view: &WebView, proxy: EventLoopProxy<Msg>, request: Request) {
    if !current(view, &request.to) {
        return;
    }
    // Limit to one active prompt across windows. Hold the lock over the
    // Keychain read/modify/write, entirely off the UI event loop.
    static ACTIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _ = std::thread::Builder::new()
        .name("hosted-passkey".into())
        .spawn(move || {
            let result = match ACTIVE.try_lock() {
                Ok(_guard) => authenticate(&request),
                Err(_) => Err(denied()),
            };
            let _ = proxy.send_event(Msg::PasskeyReply(Reply {
                to: request.to,
                result,
            }));
        });
}

fn answer(to: &Destination, result: Result<Value, Refusal>) -> String {
    let ok = result.is_ok();
    // Do not leak native Keychain errors to page code.
    let value = result.unwrap_or_else(
        |e| json!({"name":e.name,"message":"The passkey request was not completed."}),
    );
    let value = value
        .to_string()
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    format!("if(window===window.top&&location.origin==={}&&window.__psideVaultDoc==={})window.__psibrowserWebauthn?.({},{ok},{value});",
        json!(to.vault.origin),json!(to.document),json!(to.id))
}

pub fn reply(view: &WebView, answer_msg: Reply) {
    if current(view, &answer_msg.to) {
        let _ = view.evaluate_script(&answer(&answer_msg.to, answer_msg.result));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_vault_and_network_scope() {
        let a = vault("alpha.localhost:9657").unwrap();
        assert_eq!(a.origin, "https://vault.alpha.localhost:9657");
        assert!(exact(
            &format!("{}/passkey.html?mode=login", a.origin),
            &a.origin
        ));
        for u in [
            "https://vault.alpha.localhost",
            "https://vault.alpha.localhost:96570/",
            "https://vault.alpha.localhost:9657@evil.tld/",
            "https://home.alpha.localhost:9657/",
            "http://vault.alpha.localhost:9657/",
            "https://evil.vault.alpha.localhost:9657/",
            "https://vault.alpha.localhost:9657.evil.tld/",
            "about:blank",
        ] {
            assert!(!exact(u, &a.origin));
        }
        for host in [
            "",
            "bad.tld/path",
            "user@bad.tld",
            "x..y",
            "a:0",
            "a:042",
            "x:99999",
            "a:1:2",
            "a%2Fb",
        ] {
            assert!(vault(host).is_none());
        }
        assert_eq!(vault("example.org:443"), vault("example.org"));
        assert!(a.rp_id(Some("alpha.localhost")).is_ok());
        assert!(a.rp_id(Some("localhost")).is_err());
    }

    #[test]
    fn keychain_account_scopes_do_not_collide() {
        let name = |root: &str, rp: &str| {
            Scoped {
                inner: (),
                origin: vault(root).unwrap().origin,
            }
            .account(rp)
        };
        let key = name("test.tld", "test.tld");
        assert_ne!(key, "test.tld");
        assert_ne!(key, name("test.tld:4040", "test.tld"));
        assert_ne!(key, name("other.tld", "test.tld"));
        assert_ne!(key, name("test.tld", "vault.test.tld"));
    }

    #[test]
    fn only_initialized_main_frame_can_queue_one_call() {
        let vault = vault("test.tld").unwrap();
        let pending = Arc::new(AtomicBool::new(false));
        let doc = "ab".repeat(16);
        let body = format!(
            "channel:{doc}:{}",
            json!({"psibrowser":"webauthn","op":"get","id":"1.token","payload":{}})
        );
        let ask = |frame: &str, s: &str| parse(&vault, frame, "channel", s, &pending);
        assert!(ask("https://app.test.tld", &body).is_none());
        assert!(ask(&vault.origin, &body.replace("channel:", "foreign:")).is_none());
        assert!(ask(&vault.origin, &body.replace("\"get\"", "\"eval\"")).is_none());
        assert!(ask(&vault.origin, &"x".repeat(MAX_BODY + 1)).is_none());
        let call = ask(&vault.origin, &body).unwrap();
        assert!(ask(&vault.origin, &body).is_none());
        let code = answer(
            &call.to,
            Err(Refusal {
                name: "UnknownError",
                message: "private detail".into(),
            }),
        );
        assert!(!code.contains("private detail"));
        assert!(code.contains(&doc) && code.contains(&vault.origin));
        drop(call);
        assert!(ask(&vault.origin, &body).is_some());
        let init = script(&vault.origin, "token");
        assert!(init.contains("sendToPsiDE(JSON.stringify("));
        assert!(!init.contains("window.ipc.postMessage(JSON.stringify("));
    }
}
