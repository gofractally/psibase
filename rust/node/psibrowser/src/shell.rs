//! What the user sees: a window with the operating system's web view, or
//! (headless) lines on standard output.
//!
//! The web view shows two things. While the node has no recent head it
//! shows a page of this program's own (what the node is doing); after that
//! it shows the network's pages, served by the node of this process. It is
//! never taken anywhere else: a link to another site opens in the user's
//! own browser.

use crate::node::{self, NodeConfig, NodeEvent, Progress};
use psinode::run::NodeHandle;
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{NewWindowResponse, WebViewBuilder};

/// How old the head block may be for the network's pages to be shown.
const RECENT_SECONDS: i64 = 30;

/// How often the node is asked where it is.
const POLL: Duration = Duration::from_millis(500);

/// Trace only: how long after a page has loaded it is asked what it is.
const PROBE_AFTER: Duration = Duration::from_secs(4);

/// Trace only: what the page is and what the web view gives it. The
/// answer is data for a developer; nothing acts on it.
const PROBE: &str = r#"(function () {
  var storage;
  try { localStorage.setItem('psibrowser-probe', '1'); storage = localStorage.getItem('psibrowser-probe') === '1'; localStorage.removeItem('psibrowser-probe'); } catch (e) { storage = String(e); }
  return {
    url: location.href,
    title: document.title,
    text: (document.body ? document.body.innerText : '').replace(/\s+/g, ' ').slice(0, 400),
    frames: Array.prototype.map.call(document.querySelectorAll('iframe'), function (f) { return f.src; }),
    secureContext: window.isSecureContext,
    sharedWorker: typeof SharedWorker,
    serviceWorker: 'serviceWorker' in navigator,
    locks: 'locks' in navigator,
    broadcastChannel: typeof BroadcastChannel,
    indexedDB: typeof indexedDB,
    subtle: !!(window.crypto && window.crypto.subtle),
    credentials: typeof PublicKeyCredential,
    localStorage: storage,
    cookies: navigator.cookieEnabled,
    userAgent: navigator.userAgent
  };
})()"#;

/// Trace only: a page's errors, console and failed requests, told to this
/// program (`window.ipc`), in every frame.
const TRACE_HOOKS: &str = r#"(function () {
  function tell(kind, what) { try { window.ipc.postMessage(JSON.stringify({ kind: kind, at: location.href, what: String(what).slice(0, 1500) })); } catch (e) {} }
  ['error', 'warn', 'log', 'info'].forEach(function (level) {
    var original = console[level];
    console[level] = function () {
      tell('console.' + level, Array.prototype.map.call(arguments, function (a) { try { return a instanceof Error ? a.name + ': ' + a.message + ' | ' + (a.stack || '') : typeof a === 'object' ? JSON.stringify(a) : String(a); } catch (e) { return String(a); } }).join(' '));
      return original.apply(console, arguments);
    };
  });
  window.addEventListener('error', function (e) { tell('error', (e.message || '') + ' ' + (e.filename || (e.target && (e.target.src || e.target.href)) || '') + ':' + (e.lineno || '')); }, true);
  window.addEventListener('unhandledrejection', function (e) { tell('rejection', e.reason && (e.reason.stack || e.reason.message) || e.reason); });
  if (window.CredentialsContainer) ['create', 'get'].forEach(function (name) {
    var original = CredentialsContainer.prototype[name];
    if (!original) return;
    Object.defineProperty(CredentialsContainer.prototype, name, { configurable: true, writable: true, value: function (options) {
      var pk = options && options.publicKey || {};
      tell('credentials.' + name, 'called rp=' + JSON.stringify(pk.rp || pk.rpId || null) + ' extensions=' + JSON.stringify(Object.keys(pk.extensions || {})) + ' activation=' + (navigator.userActivation && navigator.userActivation.isActive));
      return original.apply(this, arguments).then(function (c) { tell('credentials.' + name, 'answered ' + (c && c.type)); return c; }, function (e) { tell('credentials.' + name, 'refused ' + (e && e.name) + ': ' + (e && e.message)); throw e; });
    } });
  });
  var originalFetch = window.fetch;
  if (originalFetch) window.fetch = function (input) {
    var url = typeof input === 'string' ? input : input && input.url;
    var method = (arguments[1] && arguments[1].method) || (input && input.method) || 'GET';
    tell('fetch', 'start ' + method + ' ' + url);
    return originalFetch.apply(this, arguments).then(function (r) { tell('fetch', r.status + ' ' + url); return r; }, function (e) { tell('fetch', 'failed ' + url + ' ' + e); throw e; });
  };
})();"#;

/// `PSIBROWSER_TRACE=1`: what the web view loads, and what each page is,
/// on standard error.
fn trace() -> bool {
    std::env::var_os("PSIBROWSER_TRACE").is_some_and(|v| !v.is_empty() && v != "0")
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The network's own pages: `<scheme>://<host>:<port>` and
/// `<scheme>://<app>.<host>:<port>`, where the scheme is `https` if the
/// node serves them over TLS (the window) and `http` if not (headless).
#[derive(Debug, Clone)]
pub struct Network {
    pub host: String,
    /// `None`: the scheme's own port, which a URL does not name (the
    /// window behind its proxy: proxy.rs).
    pub port: Option<u16>,
    pub secure: bool,
}

impl Network {
    fn scheme(&self) -> &'static str {
        if self.secure {
            "https://"
        } else {
            "http://"
        }
    }

    /// The authority of `name` (the network's host or a subdomain).
    fn authority(&self, name: &str) -> String {
        match self.port {
            Some(port) => format!("{name}:{port}"),
            None => name.to_string(),
        }
    }

    pub fn home(&self) -> String {
        format!("{}{}/", self.scheme(), self.authority(&self.host))
    }

    /// The front page of one of the network's apps.
    pub fn app(&self, app: &str) -> String {
        format!("{}{}/", self.scheme(), self.authority(&format!("{app}.{}", self.host)))
    }

    /// The port a connection to the network's pages is made to.
    pub fn connection_port(&self) -> u16 {
        self.port.unwrap_or(if self.secure { 443 } else { 80 })
    }

    /// Whether `url` is a page of the network as this process serves it.
    pub fn owns(&self, url: &str) -> bool {
        let Some(rest) = url.strip_prefix(self.scheme()) else {
            return false;
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        // No user information: `http://<host>:<port>@elsewhere/` is elsewhere.
        if authority.contains('@') {
            return false;
        }
        let name = match (authority.rsplit_once(':'), self.port) {
            (Some((name, port)), _) if port.parse::<u16>() == Ok(self.connection_port()) => name,
            (None, None) => authority,
            _ => return false,
        };
        let name = name.to_ascii_lowercase();
        name == self.host || name.strip_suffix(&self.host).is_some_and(|app| app.ends_with('.') && app.len() > 1)
    }
}

impl Network {
    /// The origin and the host of a page of the network; `None` for any
    /// other URL.
    pub fn origin_of(&self, url: &str) -> Option<(String, String)> {
        if !self.owns(url) {
            return None;
        }
        let authority = url.strip_prefix(self.scheme())?.split(['/', '?', '#']).next()?.to_ascii_lowercase();
        let host = authority.rsplit_once(':').map_or(authority.as_str(), |(host, _)| host).to_string();
        // As a browser writes an origin: without the scheme's own port.
        Some((format!("{}{}", self.scheme(), self.authority(&host)), host))
    }
}

/// Whether the web view may go to `url` itself: the network's pages, and
/// what is not a place on any network (the page of this program, `about:`).
fn stays_inside(network: &Network, url: &str) -> bool {
    network.owns(url) || !(url.starts_with("http://") || url.starts_with("https://"))
}

/// The variable that says nobody is at the program (it is driven by a
/// script): passkeys are made and used without a question, and nothing
/// outside the network is opened.
const UNATTENDED: &str = "PSIBROWSER_UNATTENDED_PASSKEYS";

fn unattended() -> bool {
    std::env::var_os(UNATTENDED).is_some_and(|v| v == "1")
}

/// WHAT POINTS OUTSIDE THE NETWORK. The window shows the network and
/// nothing else, so an address outside it is for the person's own browser.
/// But a page does not start another program: a redirect, a script, a
/// frame and a link all arrive here the same way, and the web view does
/// not say which it was. So the PERSON is asked, by this program (not by
/// the page), once at a time; an address they declined is not asked about
/// again in this run. With nobody at the program nothing is opened.
#[derive(Default)]
struct Outside {
    asking: std::sync::atomic::AtomicBool,
    declined: std::sync::Mutex<std::collections::BTreeSet<String>>,
}

/// The address as a person is shown it: no control characters, not endless.
fn shown_address(url: &str) -> String {
    let clean = || url.chars().filter(|c| !c.is_control());
    let mut shown: String = clean().take(300).collect();
    if clean().count() > 300 {
        shown.push('…');
    }
    shown
}

fn open_outside(outside: &std::sync::Arc<Outside>, network: &str, url: &str) {
    use std::sync::atomic::Ordering;
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    if unattended() {
        eprintln!("psibrowser: not opened (nobody is at the program): {}", shown_address(url));
        return;
    }
    if outside.declined.lock().is_ok_and(|declined| declined.contains(url)) || outside.asking.swap(true, Ordering::SeqCst) {
        return;
    }
    let (outside, network, url) = (outside.clone(), network.to_string(), url.to_string());
    std::thread::spawn(move || {
        if person_agrees(&network, &url) {
            if let Err(e) = std::process::Command::new("open").arg(&url).spawn() {
                log::warn!(target: "psibrowser", "open {url}: {e}");
            }
        } else if let Ok(mut declined) = outside.declined.lock() {
            declined.insert(url);
        }
        outside.asking.store(false, Ordering::SeqCst);
    });
}

/// Asks the person whether their browser is to open `url`.
#[cfg(target_os = "macos")]
fn person_agrees(network: &str, url: &str) -> bool {
    use crate::passkeys::macos::{dialog, quoted};
    dialog(&format!(
        "display dialog {} with title \"psibrowser\" buttons {{\"Not Now\", \"Open in Browser\"}} default button \"Not Now\"",
        quoted(&format!("A page of {network} points outside the network:\n\n{}\n\nOpen it in your browser?", shown_address(url)))
    ))
    .is_some_and(|answer| answer.contains("Open in Browser"))
}

/// (No way to ask here: the address is said, and not opened.)
#[cfg(not(target_os = "macos"))]
fn person_agrees(_network: &str, url: &str) -> bool {
    eprintln!("psibrowser: outside the network, not opened: {}", shown_address(url));
    false
}

/// Asks the node where it is, every [`POLL`], until the node is gone.
fn watch(node: NodeHandle, tell: impl Fn(Progress) + Send + 'static) {
    let _ = std::thread::Builder::new().name("psibrowser-watch".to_string()).spawn(move || {
        while let Some(progress) = node.blocking_call(|node| Progress::of(node)) {
            tell(progress);
            std::thread::sleep(POLL);
        }
    });
}

fn progress_line(progress: &Progress) -> String {
    if progress.head == 0 {
        return format!("no chain yet; {} peer(s)", progress.peers);
    }
    format!(
        "block {} (irreversible {}), {} s old; {} peer(s)",
        progress.head,
        progress.irreversible,
        (now() - progress.head_time).max(0),
        progress.peers
    )
}

/// The node without a window. Returns the exit status.
pub fn headless(config: NodeConfig) -> u8 {
    let network = Network { host: config.host.clone(), port: Some(config.port), secure: false };
    let (tx, rx) = mpsc::channel::<Result<Progress, Result<i32, String>>>();
    let tell = {
        let tx = tx.clone();
        let home = network.home();
        move |event| match event {
            NodeEvent::Started(handle) => {
                println!("psibrowser: serving {home}");
                let tx = tx.clone();
                watch(handle, move |progress| {
                    let _ = tx.send(Ok(progress));
                });
            }
            NodeEvent::Ended(result) => {
                let _ = tx.send(Err(result));
            }
        }
    };
    if let Err(e) = node::spawn(config, tell) {
        eprintln!("psibrowser: {e}");
        return 1;
    }
    drop(tx);
    let mut last = (0u32, usize::MAX);
    for message in rx {
        match message {
            Ok(progress) => {
                if (progress.head, progress.peers) != last {
                    last = (progress.head, progress.peers);
                    println!("psibrowser: {}", progress_line(&progress));
                }
            }
            Err(Ok(code)) => return code as u8,
            Err(Err(message)) => {
                eprintln!("psibrowser: {message}");
                return 1;
            }
        }
    }
    1
}

enum UserEvent {
    Node(NodeEvent),
    /// Light mode runs (light.rs): what it serves from.
    Light(std::sync::Arc<psibrowser_light::serve::Light>),
    /// Light mode: time to say again where the network was followed to.
    LightTick,
    Progress(Progress),
    /// A page asked for a new window on a page of the network: it is shown
    /// in this one.
    Go(String),
    Title(String),
    /// An item of the menu bar was chosen: its id.
    Menu(String),
    /// The passive reader of the node's store, once the node runs.
    Store(psinode_storage::HealthReader),
    /// The web view began or finished loading a page.
    Loaded { finished: bool },
    /// The node's word on who is signed in at `host` (session.rs);
    /// `account` is `None` for nobody.
    Who { host: String, account: Option<String> },
    /// Trace only: report what the page in the web view is.
    Probe,
    /// A page's request to the passkeys of this program.
    WebAuthn(WebAuthnCall),
    /// Its answer: the script that gives it to the page, for the page at
    /// `origin` only.
    WebAuthnAnswer { origin: String, script: String },
}

/// The menu bar. Without one a macOS window has no Copy and Paste either.
///
/// "Node Settings…" is the node's own administration app (`x-admin`): the
/// node is the user's and runs in this process, so it is a part of this
/// program's settings and asks for no sign-in (the node takes a loopback
/// connection as its operator's).
#[cfg(target_os = "macos")]
fn menu_bar(proxy: tao::event_loop::EventLoopProxy<UserEvent>, light_mode: bool) -> Option<muda::Menu> {
    use muda::accelerator::{Accelerator, Code, Modifiers, CMD_OR_CTRL};
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    let item = |id: &str, text: &str, mods: Modifiers, key: Code| {
        MenuItem::with_id(id, text, true, Some(Accelerator::new(mods, key)))
    };
    let app = Submenu::with_items(
        "psibrowser",
        true,
        &[
            &item("settings", "Node Settings…", CMD_OR_CTRL, Code::Comma),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::separator(),
            // Not the predefined Quit: that ends the process, and the node
            // must be stopped first.
            &item("quit", "Quit psibrowser", CMD_OR_CTRL, Code::KeyQ),
        ],
    )
    .ok()?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(None),
            &PredefinedMenuItem::redo(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::select_all(None),
        ],
    )
    .ok()?;
    let view = Submenu::with_items(
        "View",
        true,
        &[
            &item("home", "Home", CMD_OR_CTRL | Modifiers::SHIFT, Code::KeyH),
            // Light mode's page to open an app by its name. (In full mode
            // the item is there and disabled: the node has no such page.)
            &MenuItem::with_id("open-app", "Open App…", light_mode, Some(Accelerator::new(CMD_OR_CTRL, Code::KeyL))),
            &item("back", "Back", CMD_OR_CTRL, Code::BracketLeft),
            &item("forward", "Forward", CMD_OR_CTRL, Code::BracketRight),
            &item("reload", "Reload", CMD_OR_CTRL, Code::KeyR),
            &PredefinedMenuItem::separator(),
            &item("storage", "Storage Monitor", CMD_OR_CTRL | Modifiers::SHIFT, Code::KeyM),
        ],
    )
    .ok()?;
    let window = Submenu::with_items("Window", true, &[&PredefinedMenuItem::minimize(None), &PredefinedMenuItem::fullscreen(None)]).ok()?;
    let menu = Menu::with_items(&[&app, &edit, &view, &window]).ok()?;
    menu.init_for_nsapp();
    let proxy = std::sync::Mutex::new(proxy);
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        if let Ok(proxy) = proxy.lock() {
            let _ = proxy.send_event(UserEvent::Menu(event.id().0.clone()));
        }
    })));
    Some(menu)
}

/// The time between two frames of the storage monitor.
const MONITOR_FRAME: Duration = Duration::from_millis(16);

/// The storage monitor's window: drawn by this program, pixel by pixel,
/// from the store's own header (monitor.rs). No page is in it.
struct MonitorWindow {
    window: std::rc::Rc<tao::window::Window>,
    surface: softbuffer::Surface<std::rc::Rc<tao::window::Window>, std::rc::Rc<tao::window::Window>>,
    monitor: crate::monitor::Monitor,
    last_frame: std::time::Instant,
    frames: u64,
    face: crate::monitor::Typeface,
}

impl MonitorWindow {
    fn open(target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, reader: psinode_storage::HealthReader) -> Option<MonitorWindow> {
        let window = WindowBuilder::new()
            .with_title("Storage — psibrowser")
            .with_inner_size(tao::dpi::LogicalSize::new(900.0, 560.0))
            .build(target)
            .ok()?;
        let window = std::rc::Rc::new(window);
        let context = softbuffer::Context::new(window.clone()).ok()?;
        let surface = softbuffer::Surface::new(&context, window.clone()).ok()?;
        let mut open = MonitorWindow {
            window,
            surface,
            monitor: crate::monitor::Monitor::new(reader),
            last_frame: std::time::Instant::now(),
            frames: 0,
            face: crate::monitor::Typeface::system(),
        };
        open.frame(std::time::Instant::now()).then_some(open)
    }

    /// Reads the store and draws it. `false`: the store is gone, or the
    /// window cannot be drawn to.
    fn frame(&mut self, now: std::time::Instant) -> bool {
        self.last_frame = now;
        let Some(health) = self.monitor.step(now) else {
            return false;
        };
        let size = self.window.inner_size();
        let (Some(width), Some(height)) = (std::num::NonZeroU32::new(size.width), std::num::NonZeroU32::new(size.height)) else {
            // Minimized: nothing to draw on, and nothing wrong.
            return true;
        };
        if self.surface.resize(width, height).is_err() {
            return false;
        }
        let Ok(mut buffer) = self.surface.buffer_mut() else {
            return false;
        };
        let mut canvas = crate::monitor::Canvas { pixels: &mut buffer, width: size.width as usize, height: size.height as usize, face: &mut self.face };
        self.monitor.view.draw(&health, &mut canvas, self.window.scale_factor().round() as usize);
        self.frames += 1;
        // Trace only: PSIBROWSER_MONITOR_DUMP=<file> keeps the picture of
        // every 120th frame there (a PPM), for whoever cannot see the window.
        if trace() && self.frames.is_multiple_of(120) {
            if let Ok(path) = std::env::var("PSIBROWSER_MONITOR_DUMP") {
                let mut file = format!("P6\n{} {}\n255\n", size.width, size.height).into_bytes();
                file.extend(buffer.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                let _ = std::fs::write(path, file);
            }
        }
        buffer.present().is_ok()
    }
}

/// The page's side of the passkeys of this program.
const WEBAUTHN: &str = include_str!("webauthn.js");

/// A request of [`WEBAUTHN`], with where it came from.
struct WebAuthnCall {
    /// The URL of the frame that sent it
    frame: String,
    id: String,
    op: String,
    payload: serde_json::Value,
}

impl WebAuthnCall {
    fn parse(frame: &str, body: &str) -> Option<WebAuthnCall> {
        let message: serde_json::Value = serde_json::from_str(body).ok()?;
        if message.get("psibrowser")?.as_str()? != "webauthn" {
            return None;
        }
        Some(WebAuthnCall {
            frame: frame.to_string(),
            id: message.get("id")?.as_str()?.to_string(),
            op: message.get("op")?.as_str()?.to_string(),
            payload: message.get("payload").cloned().unwrap_or_default(),
        })
    }
}

/// The script that gives a passkey request its answer.
fn webauthn_answer(id: &str, result: Result<serde_json::Value, crate::passkeys::Refusal>) -> String {
    let (ok, value) = match result {
        Ok(value) => (true, value),
        Err(refusal) => (false, serde_json::json!({ "name": refusal.name, "message": refusal.message })),
    };
    // JSON is a JavaScript expression once `<` cannot end a script and the
    // two separators JSON allows raw are escaped.
    let literal = |value: &serde_json::Value| {
        value.to_string().replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
    };
    format!(
        "window.__psibrowserWebauthn&&window.__psibrowserWebauthn({},{ok},{});",
        literal(&serde_json::Value::from(id)),
        literal(&value)
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The page of this program: what the node is doing.
fn own_page(heading: &str, detail: &str) -> String {
    format!(
        "<!doctype html><meta charset=utf-8><title>psibrowser</title>\
<style>html{{font:15px/1.5 -apple-system,system-ui,sans-serif;color-scheme:light dark}}\
body{{max-width:34rem;margin:22vh auto;padding:0 1.5rem}}h1{{font-size:1.25rem;font-weight:600}}\
p{{opacity:.75;white-space:pre-wrap}}</style>\
<h1>{}</h1><p id=detail>{}</p>",
        escape(heading),
        escape(detail)
    )
}

/// The node with a window. Returns the exit status.
/// What this program adds to the web view's user agent, after a space:
/// `psibrowser/<version> (<full|light>)`, for example
/// `psibrowser/0.29.0 (light)`. So that a page of the network can SHOW
/// which way it is being used ("Ways to use <network>"). It is a thing a
/// page is told and any browser could say: nothing may be granted on it.
pub fn agent_token(light: bool) -> String {
    format!("psibrowser/{} ({})", env!("CARGO_PKG_VERSION"), if light { "light" } else { "full" })
}

/// Light mode without a window (light.rs): the listener only. Runs until
/// the process is stopped. Returns the exit status if it could not start.
pub fn headless_light(config: NodeConfig, options: crate::light::LightOptions) -> u8 {
    let network = Network { host: config.host.clone(), port: Some(config.port), secure: false };
    let light = match crate::light::start(&config, &options) {
        Ok(light) => light,
        Err(message) => {
            eprintln!("psibrowser: {message}");
            return 1;
        }
    };
    println!("psibrowser: light mode: following the network {}", psibrowser_light::hex(&light.chain));
    println!("psibrowser: serving {}", network.home());
    let mut last = None;
    loop {
        let status = light.status();
        let key = (status.proven.map(|(block, _)| block), status.changes, status.sites);
        if last != Some(key) {
            println!("psibrowser: {}", crate::light::status_line(&status));
            last = Some(key);
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

pub fn window(config: NodeConfig, no_wait: bool, light_options: Option<crate::light::LightOptions>) -> u8 {
    let light_mode = light_options.is_some();
    // Over TLS where the node serves it (tls.rs): the web view keeps a
    // `Secure` cookie only from a page it loaded over HTTPS.
    let network = match (&config.name, config.tls_port) {
        // Under the network's own name, through the proxy of this program
        // (proxy.rs): no port in a URL, as in any browser.
        (Some(name), Some(_)) => Network { host: name.clone(), port: None, secure: true },
        (_, Some(port)) => Network { host: config.host.clone(), port: Some(port), secure: true },
        (_, None) => Network { host: config.host.clone(), port: Some(config.port), secure: false },
    };
    let proxied = config.name.as_ref().and(config.tls_port);
    let config_socket = node::admin_socket(&config);
    let peers = config.peers.len();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let window = match WindowBuilder::new()
        .with_title("psibrowser")
        .with_inner_size(tao::dpi::LogicalSize::new(1180.0, 820.0))
        .build(&event_loop)
    {
        Ok(window) => window,
        Err(e) => {
            eprintln!("psibrowser: no window: {e}");
            return 1;
        }
    };
    let waiting = if light_mode {
        "Following the network by its producers' signatures."
    } else if peers == 0 {
        "No peer was named (--peer): this node has only what its database already holds."
    } else {
        "Connecting to the network."
    };
    // PSIBROWSER_UNATTENDED_PASSKEYS=1 (for driving this with nobody at
    // it): passkeys made and used without a question, kept in memory only.
    let authenticator = if unattended() {
        eprintln!("psibrowser: PSIBROWSER_UNATTENDED_PASSKEYS: passkeys are made and used without asking and are not kept");
        Some(crate::passkeys::unattended())
    } else {
        crate::passkeys::platform()
    }
    .map(std::sync::Arc::new);
    let builder = WebViewBuilder::new();
    // What pages keep (their storage, their cookies) belongs to this
    // browser's data directory, as the chain's state does: another
    // directory is another network or another start, and sees none of it.
    // (macOS 14 and later; the web view has no directory of its own to set.)
    #[cfg(target_os = "macos")]
    let builder = {
        use sha2::{Digest, Sha256};
        use wry::WebViewBuilderExtDarwin;
        let place = config.database.parent().unwrap_or(&config.database);
        let place = place.canonicalize().unwrap_or_else(|_| place.to_path_buf());
        let digest = Sha256::digest(format!("psibrowser pages of {}", place.display()).as_bytes());
        let mut identifier = [0u8; 16];
        identifier.copy_from_slice(&digest[..16]);
        builder.with_data_store_identifier(identifier)
    };
    let outside = std::sync::Arc::new(Outside::default());
    // Where the window starts and what "Home" means. Light mode: the Home
    // app's own address (the network's own address is no app's: a node
    // answers it with a redirect and has no folder to check). Full mode:
    // the network's own address, which this program's node sends on.
    let start = if light_mode { network.app("home") } else { network.home() };
    let builder = builder
        .with_html(own_page(if light_mode { "Starting light mode" } else { "Starting the node" }, waiting))
        .with_navigation_handler({
            let (network, outside) = (network.clone(), outside.clone());
            move |url| {
                if stays_inside(&network, &url) {
                    return true;
                }
                if trace() {
                    eprintln!("psibrowser: outside the network, not followed: {}", shown_address(&url));
                }
                open_outside(&outside, &network.host, &url);
                false
            }
        })
        .with_new_window_req_handler({
            let (network, outside) = (network.clone(), outside.clone());
            let proxy = event_loop.create_proxy();
            move |url, _| {
                if network.owns(&url) {
                    let _ = proxy.send_event(UserEvent::Go(url));
                } else {
                    open_outside(&outside, &network.host, &url);
                }
                NewWindowResponse::Deny
            }
        })
        .with_devtools(trace())
        // Passkeys, where this program keeps them (passkeys.rs). Before
        // the trace hooks, which then see the calls of either.
        .with_initialization_script(if authenticator.is_some() { WEBAUTHN } else { "" })
        .with_initialization_script(if trace() { TRACE_HOOKS } else { "" })
        .with_ipc_handler({
            let proxy = event_loop.create_proxy();
            move |request| {
                // `uri` is the URL of the frame that sent it (the web
                // view's word, not the page's).
                let body = request.body();
                if let Some(call) = WebAuthnCall::parse(&request.uri().to_string(), body) {
                    let _ = proxy.send_event(UserEvent::WebAuthn(call));
                } else if trace() {
                    // Trace only: the hooks are not in a page otherwise,
                    // and nothing acts on what a page says here.
                    eprintln!("psibrowser: js {body}");
                }
            }
        })
        .with_on_page_load_handler({
            let proxy = event_loop.create_proxy();
            move |event, url| {
                let _ = proxy.send_event(UserEvent::Loaded { finished: matches!(event, wry::PageLoadEvent::Finished) });
                if !trace() {
                    return;
                }
                let what = match event {
                    wry::PageLoadEvent::Started => "started",
                    wry::PageLoadEvent::Finished => "finished",
                };
                eprintln!("psibrowser: page {what} {url}");
                if matches!(event, wry::PageLoadEvent::Finished) {
                    // What the page became, once its scripts have had a
                    // moment (trace only).
                    let proxy = proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(PROBE_AFTER);
                        let _ = proxy.send_event(UserEvent::Probe);
                    });
                }
            }
        })
        .with_document_title_changed_handler({
            let proxy = event_loop.create_proxy();
            move |title| {
                let _ = proxy.send_event(UserEvent::Title(title));
            }
        });
    // Trace only: a page keeps its timers when the window is not in front
    // (a script that drives it must not stop when the display sleeps).
    // Otherwise the web view treats a page out of sight as it always does.
    let builder = if trace() { builder.with_background_throttling(wry::BackgroundThrottlingPolicy::Disabled) } else { builder };
    let webview = match builder.build(&window) {
        Ok(webview) => webview,
        Err(e) => {
            eprintln!("psibrowser: no web view: {e}");
            return 1;
        }
    };

    // The web view's WebCrypto master key comes from this program, not
    // from the user's keychain (webcrypto.rs, with what must change before
    // this is shipped).
    #[cfg(target_os = "macos")]
    {
        use wry::WebViewExtMacOS;
        // THE PROGRAM SAYS WHAT IT IS: the web view's own user agent,
        // and after it one token of this program's ([`agent_token`]).
        {
            use objc2::msg_send;
            use objc2_foundation::NSString;
            let wk = webview.webview();
            let object: &objc2::runtime::AnyObject = &wk;
            // SAFETY: messages a WKWebView: asks for a value by key (an
            // NSString or nil) and sets its custom user agent.
            unsafe {
                let own: *mut NSString = msg_send![object, valueForKey: &*NSString::from_str("userAgent")];
                let own = if own.is_null() { String::new() } else { (*own).to_string() };
                // (What WebKit on a Mac has said since it froze the string, if it did not say.)
                let own = if own.is_empty() { "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)".to_string() } else { own };
                let _: () = msg_send![object, setCustomUserAgent: &*NSString::from_str(&format!("{own} {}", agent_token(light_mode)))];
            }
        }
        let place = config.database.parent().unwrap_or(&config.database);
        match crate::webcrypto::master_key(place) {
            Ok(key) => {
                let wk = webview.webview();
                let object: &objc2::runtime::AnyObject = &wk;
                if !crate::webcrypto::install(object, key, trace()) {
                    eprintln!("psibrowser: the web view will ask the keychain for its WebCrypto master key (its delegate could not be given one)");
                }
            }
            Err(e) => eprintln!("psibrowser: the web view will ask the keychain for its WebCrypto master key: {e}"),
        }
        // Every connection of the window goes to the proxy of this
        // program: the network's name is this node and nothing else, and
        // any other connection is passed on untouched (proxy.rs).
        if let Some(node_port) = proxied {
            let wk = webview.webview();
            let object: &objc2::runtime::AnyObject = &wk;
            let started = crate::proxy::start(crate::proxy::Route { name: network.host.clone(), node_port });
            if !started.is_ok_and(|address| crate::proxy::use_proxy(object, address)) {
                eprintln!("psibrowser: the window could not be given its proxy; pages under {} will not load", network.host);
            }
        }
        // The node's certificate is this program's own: the window takes
        // exactly that one, from exactly that server (tls.rs).
        if network.secure {
            let trusted = crate::tls::identity(place, &network.host).map(|identity| {
                let wk = webview.webview();
                let object: &objc2::runtime::AnyObject = &wk;
                crate::tls::trust(object, identity.certificate, &network.host, network.connection_port(), trace())
            });
            if !matches!(trusted, Ok(true)) {
                eprintln!("psibrowser: the window cannot be made to trust this node's certificate; its pages will not load");
            }
        }
    }

    let tell = {
        let proxy = event_loop.create_proxy();
        move |event| {
            let _ = proxy.send_event(UserEvent::Node(event));
        }
    };
    match light_options {
        // Light mode: no node. Its start asks a provider, so it is not
        // done on the window's thread.
        Some(options) => {
            let proxy = event_loop.create_proxy();
            let started = std::thread::Builder::new().name("psibrowser-light".to_string()).spawn(move || match crate::light::start(&config, &options) {
                Ok(light) => {
                    let _ = proxy.send_event(UserEvent::Light(light));
                    loop {
                        std::thread::sleep(Duration::from_secs(2));
                        if proxy.send_event(UserEvent::LightTick).is_err() {
                            return;
                        }
                    }
                }
                Err(message) => {
                    let _ = proxy.send_event(UserEvent::Node(NodeEvent::Ended(Err(message))));
                }
            });
            if let Err(e) = started {
                eprintln!("psibrowser: {e}");
                return 1;
            }
        }
        None => {
            if let Err(e) = node::spawn(config, tell) {
                eprintln!("psibrowser: {e}");
                return 1;
            }
        }
    }
    // Light mode, once it runs.
    let mut light: Option<std::sync::Arc<psibrowser_light::serve::Light>> = None;

    // Whether the web view is on the network's pages (or on this program's).
    let mut live = false;
    // The node's end, once it has ended; `closing`: the user closed the window.
    let mut ended: Option<Result<i32, String>> = None;
    let mut closing = false;
    let mut page_title = String::new();
    // Who the node says is signed in at the page in the window, and at
    // which host that was asked (session.rs); and how the node is asked.
    let mut who: Option<(String, Option<String>)> = None;
    let mut last_title = String::new();
    let mut ticks = 0u32;
    let node_socket = config_socket;
    let ask_who = {
        let proxy = event_loop.create_proxy();
        move |webview: &wry::WebView, host: String| {
            #[cfg(target_os = "macos")]
            {
                use wry::WebViewExtMacOS;
                let wk = webview.webview();
                let object: &objc2::runtime::AnyObject = &wk;
                let proxy = proxy.clone();
                let asked = host.clone();
                let node_socket = node_socket.clone();
                crate::session::cookies_for(object, host, move |cookies| {
                    let (proxy, host, node_socket) = (proxy.clone(), asked.clone(), node_socket.clone());
                    std::thread::spawn(move || {
                        if let Some(account) = crate::session::whoami(&node_socket, &host, &cookies) {
                            let _ = proxy.send_event(UserEvent::Who { host, account });
                        }
                    });
                });
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (webview, host, &proxy);
        }
    };
    // Kept for as long as the window is: the menu bar is its items.
    #[cfg(target_os = "macos")]
    let _menu = menu_bar(event_loop.create_proxy(), light_mode);
    // The storage monitor: the reader of the node's store, and the
    // monitor's window while it is open (monitor.rs).
    let mut store: Option<psinode_storage::HealthReader> = None;
    let mut monitor: Option<MonitorWindow> = None;
    // Whether the node runs (it has handed out its handle).
    let mut node_runs = false;
    let mut progress = Progress::default();
    // One passkey request at a time, as in a browser.
    let passkey_busy = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let proxy = event_loop.create_proxy();
    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        let mut retitle = false;
        match event {
            Event::UserEvent(UserEvent::Node(NodeEvent::Started(handle))) => {
                node_runs = true;
                {
                    let (handle, proxy) = (handle.clone(), proxy.clone());
                    std::thread::spawn(move || {
                        if let Some(Some(reader)) = handle.blocking_call(|node| node::health_reader(node)) {
                            let _ = proxy.send_event(UserEvent::Store(reader));
                        }
                    });
                }
                let proxy = proxy.clone();
                watch(handle, move |progress| {
                    let _ = proxy.send_event(UserEvent::Progress(progress));
                });
            }
            Event::UserEvent(UserEvent::Node(NodeEvent::Ended(result))) => {
                if closing {
                    *control_flow = ControlFlow::ExitWithCode(match result {
                        Ok(code) => code,
                        Err(_) => 1,
                    });
                    return;
                }
                // Stopped from outside (a signal to the process): that
                // was a request to quit, as closing the window is.
                if result == Ok(0) {
                    *control_flow = ControlFlow::ExitWithCode(0);
                    return;
                }
                let detail = match &result {
                    Ok(code) => format!("The node stopped with status {code}. Its log has the reason."),
                    Err(message) => message.clone(),
                };
                let heading = if light_mode { "The network could not be followed" } else { "The node is not running" };
                let _ = webview.load_html(&own_page(heading, &detail));
                live = false;
                ended = Some(result);
                retitle = true;
            }
            Event::UserEvent(UserEvent::Progress(now_at)) => {
                if !live && ended.is_none() {
                    if no_wait || now_at.caught_up(now(), RECENT_SECONDS) {
                        live = true;
                        let _ = webview.load_url(&start);
                    } else if now_at != progress {
                        let heading = if now_at.head == 0 { "Waiting for the network" } else { "Syncing" };
                        let detail = serde_free_json_string(&progress_line(&now_at));
                        let _ = webview.evaluate_script(&format!(
                            "document.querySelector('h1').textContent={};document.getElementById('detail').textContent={};",
                            serde_free_json_string(heading),
                            detail
                        ));
                    }
                }
                retitle = now_at != progress;
                progress = now_at;
                // A session can end or begin with no page loading: ask
                // again every few seconds.
                ticks = ticks.wrapping_add(1);
                if live && ticks.is_multiple_of(6) {
                    if let Some((_, host)) = webview.url().ok().and_then(|url| network.origin_of(&url)) {
                        ask_who(&webview, host);
                    }
                }
            }
            Event::UserEvent(UserEvent::Light(started)) => {
                light = Some(started);
                live = true;
                let _ = webview.load_url(&start);
                retitle = true;
            }
            Event::UserEvent(UserEvent::LightTick) => {
                retitle = true;
            }
            Event::UserEvent(UserEvent::Go(url)) => {
                if live {
                    let _ = webview.load_url(&url);
                }
            }
            Event::UserEvent(UserEvent::WebAuthn(call)) => {
                use std::sync::atomic::Ordering;
                // Answered only for the page the user is looking at: the
                // frame that asks must be of the same origin as the page
                // in the web view (the answer is given to that page), and
                // that must be a page of the network.
                let page = webview.url().ok().and_then(|url| network.origin_of(&url));
                let asker = network.origin_of(&call.frame);
                let (Some(authenticator), Some((origin, host)), true) = (authenticator.clone(), asker.clone(), live && page == asker)
                else {
                    if trace() {
                        eprintln!("psibrowser: a passkey request from {} was not taken", call.frame);
                    }
                    return;
                };
                let proxy = proxy.clone();
                if passkey_busy.swap(true, Ordering::SeqCst) {
                    let script = webauthn_answer(
                        &call.id,
                        Err(crate::passkeys::Refusal { name: "InvalidStateError", message: "A request is already pending.".to_string() }),
                    );
                    let _ = proxy.send_event(UserEvent::WebAuthnAnswer { origin, script });
                    return;
                }
                let busy = passkey_busy.clone();
                let from = crate::passkeys::Origin { origin: origin.clone(), host, network: network.host.clone() };
                // The user is asked on a thread of its own: the window goes on.
                std::thread::spawn(move || {
                    let result = authenticator.handle(&from, &call.op, &call.payload);
                    busy.store(false, Ordering::SeqCst);
                    let _ = proxy.send_event(UserEvent::WebAuthnAnswer { origin, script: webauthn_answer(&call.id, result) });
                });
            }
            Event::UserEvent(UserEvent::WebAuthnAnswer { origin, script }) => {
                // The page may have changed while the user was asked: the
                // answer is for the origin that asked and for no other.
                let page = webview.url().ok().and_then(|url| network.origin_of(&url));
                if page.is_some_and(|(now, _)| now == origin) {
                    let _ = webview.evaluate_script(&script);
                }
            }
            Event::UserEvent(UserEvent::Loaded { finished }) => {
                let host = webview.url().ok().and_then(|url| network.origin_of(&url)).map(|(_, host)| host);
                // Another host's page: what was known was of the last one.
                if who.as_ref().map(|(at, _)| at) != host.as_ref() {
                    who = None;
                }
                // The title of the page before is not this page's.
                if !finished {
                    page_title.clear();
                }
                if let (true, Some(host)) = (finished, host) {
                    ask_who(&webview, host);
                }
                retitle = true;
            }
            Event::UserEvent(UserEvent::Who { host, account }) => {
                let here = webview.url().ok().and_then(|url| network.origin_of(&url)).map(|(_, host)| host);
                if here.as_ref() == Some(&host) {
                    who = Some((host, account));
                    retitle = true;
                }
            }
            Event::UserEvent(UserEvent::Store(reader)) => {
                store = Some(reader);
                // Trace only: PSIBROWSER_MENU chooses a menu item at start
                // (nobody is there to choose it when this is driven by script).
                if trace() {
                    if let Ok(id) = std::env::var("PSIBROWSER_MENU") {
                        let _ = proxy.send_event(UserEvent::Menu(id));
                    }
                }
            }
            // The monitor's own window: closing it closes the monitor.
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. }
                if monitor.as_ref().is_some_and(|m| m.window.id() == window_id) =>
            {
                monitor = None;
            }
            Event::UserEvent(UserEvent::Menu(id)) => match id.as_str() {
                "storage" => match (&monitor, &store) {
                    (Some(open), _) => open.window.set_focus(),
                    (None, Some(reader)) => monitor = MonitorWindow::open(target, reader.clone()),
                    (None, None) => {}
                },
                // The node's own administration app, from the node of this
                // process. Also while it syncs: that is when a peer is added.
                "settings" | "home" if node_runs && ended.is_none() => {
                    live = true;
                    let url = if id == "settings" { network.app("x-admin") } else { start.clone() };
                    let _ = webview.load_url(&url);
                }
                "home" if light.is_some() => {
                    let _ = webview.load_url(&start);
                }
                // Light mode's own page to open an app by its name (the
                // window has no address bar).
                "open-app" if light.is_some() => {
                    let _ = webview.load_url(&format!("{}{}", start.trim_end_matches('/'), psibrowser_light::serve::GO));
                }
                "back" if live => {
                    let _ = webview.go_back();
                }
                "forward" if live => {
                    let _ = webview.go_forward();
                }
                "reload" if live => {
                    let _ = webview.reload();
                }
                "quit" => match &ended {
                    Some(result) => {
                        *control_flow = ControlFlow::ExitWithCode(match result {
                            Ok(code) => *code,
                            Err(_) => 1,
                        });
                    }
                    // Light mode has no node to stop first.
                    None if light_mode => *control_flow = ControlFlow::ExitWithCode(0),
                    None => {
                        closing = true;
                        window.set_visible(false);
                        node::request_stop();
                    }
                },
                _ => {}
            },
            Event::UserEvent(UserEvent::Probe) => {
                let _ = webview.evaluate_script_with_callback(PROBE, |answer| {
                    eprintln!("psibrowser: probe {answer}");
                });
                // PSIBROWSER_EVAL: a developer's script, run in each page.
                if let Ok(script) = std::env::var("PSIBROWSER_EVAL") {
                    let _ = webview.evaluate_script_with_callback(&script, |answer| {
                        eprintln!("psibrowser: eval {answer}");
                    });
                }
            }
            Event::UserEvent(UserEvent::Title(title)) => {
                page_title = title;
                retitle = true;
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } if window_id == window.id() => {
                match &ended {
                    Some(result) => {
                        *control_flow = ControlFlow::ExitWithCode(match result {
                            Ok(code) => *code,
                            Err(_) => 1,
                        });
                    }
                    // Light mode has no node to stop first.
                    None if light_mode => *control_flow = ControlFlow::ExitWithCode(0),
                    None => {
                        closing = true;
                        window.set_visible(false);
                        node::request_stop();
                    }
                }
            }
            _ => {}
        }
        // The monitor draws a frame about 60 times a second while it is open.
        if let Some(open) = &mut monitor {
            let now = std::time::Instant::now();
            if now.duration_since(open.last_frame) >= MONITOR_FRAME && !open.frame(now) {
                monitor = None;
            }
        }
        if let Some(open) = &monitor {
            *control_flow = ControlFlow::WaitUntil(open.last_frame + MONITOR_FRAME);
        }
        if retitle {
            let here = if live { webview.url().ok().and_then(|url| network.origin_of(&url)).map(|(_, host)| host) } else { None };
            let text = match (&here, &light) {
                // Light mode: whether what the page is made of was checked.
                // (Who is signed in is not said: only a provider could be
                // asked, and the title holds what this program vouches for.)
                (Some(host), Some(light)) => crate::light::title(light, host, &page_title),
                (None, Some(light)) => crate::session::title(None, &crate::light::status_line(&light.status()), ""),
                (Some(host), None) => {
                    let state = if ended.is_some() { "node stopped".to_string() } else { format!("block {}", progress.head) };
                    let known = who.as_ref().filter(|(at, _)| at == host).map(|(_, account)| account);
                    crate::session::title(Some((host, known)), &state, &page_title)
                }
                (None, None) => {
                    let state = if ended.is_some() { if light_mode { "not following the network".to_string() } else { "node stopped".to_string() } } else if light_mode { "light mode".to_string() } else { progress_line(&progress) };
                    crate::session::title(None, &state, "")
                }
            };
            if trace() && text != last_title {
                eprintln!("psibrowser: title {text}");
            }
            if text != last_title {
                window.set_title(&text);
                last_title = text;
            }
        }
    })
}

/// `text` as a JavaScript string literal.
fn serde_free_json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '<' => out.push_str("\\u003c"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_networks_pages() {
        let network = Network { host: "psibase.localhost".to_string(), port: Some(8080), secure: false };
        for url in [
            "http://psibase.localhost:8080/",
            "http://tokens.psibase.localhost:8080/a?b#c",
            "http://Tokens.Psibase.Localhost:8080",
        ] {
            assert!(network.owns(url), "{url}");
        }
        for url in [
            "https://psibase.localhost:8080/",
            "http://psibase.localhost/",
            "http://psibase.localhost:8081/",
            "http://evilpsibase.localhost:8080/",
            "http://.psibase.localhost:8080/",
            "http://psibase.localhost:8080@example.com/",
            "http://example.com/psibase.localhost:8080",
            "http://psibase.localhost.example.com:8080/",
        ] {
            assert!(!network.owns(url), "{url}");
        }
        let secure = Network { secure: true, ..network.clone() };
        assert!(secure.owns("https://tokens.psibase.localhost:8080/"));
        assert!(!secure.owns("http://tokens.psibase.localhost:8080/"));
        assert_eq!(secure.home(), "https://psibase.localhost:8080/");
        assert_eq!(
            secure.origin_of("https://Tokens.psibase.localhost:8080/a"),
            Some(("https://tokens.psibase.localhost:8080".to_string(), "tokens.psibase.localhost".to_string()))
        );
        // Behind the proxy: the network's own name, and no port.
        let named = Network { host: "psinet.example".to_string(), port: None, secure: true };
        assert_eq!(named.home(), "https://psinet.example/");
        assert_eq!(named.app("x-admin"), "https://x-admin.psinet.example/");
        assert!(named.owns("https://tokens.psinet.example/a"));
        assert!(named.owns("https://tokens.psinet.example:443/a"));
        assert!(!named.owns("https://tokens.psinet.example:8443/a"));
        assert!(!named.owns("https://psinet.example.evil.com/"));
        assert_eq!(
            named.origin_of("https://Tokens.psinet.example:443/a"),
            Some(("https://tokens.psinet.example".to_string(), "tokens.psinet.example".to_string()))
        );
        // Light mode's first page: the Home app's own address.
        assert_eq!(network.app("home"), "http://home.psibase.localhost:8080/");
        // The network's redirect of its own address to an app is a page of
        // the network; the provider's own port is not.
        assert!(stays_inside(&network, "http://www.psibase.localhost:8080/"));
        assert!(!stays_inside(&network, "http://www.psibase.localhost:8180/"));
        assert_eq!(shown_address("https://example.com/\u{7}a"), "https://example.com/a");
        assert!(stays_inside(&network, "about:blank"));
        assert!(!stays_inside(&network, "https://example.com/"));
    }

    #[test]
    fn the_token_of_the_user_agent() {
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(agent_token(true), format!("psibrowser/{version} (light)"));
        assert_eq!(agent_token(false), format!("psibrowser/{version} (full)"));
    }

    #[test]
    fn script_strings() {
        assert_eq!(serde_free_json_string("a\"b\\c\n</script>"), "\"a\\\"b\\\\c\\n\\u003c/script>\"");
    }
}
