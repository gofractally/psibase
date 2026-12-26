//! PsiDE distribution of PsiBrowser. A separate producer owns the development chain.
//! The editor and local Home have separate origins, navigation policies and data stores.
#[path = "../hosted_passkeys.rs"]
mod hosted_passkeys;
#[path = "../network.rs"]
mod network;
#[path = "../owner_approval.rs"]
mod owner_approval;
#[path = "../owner_key.rs"]
mod owner_key;
#[path = "../passkeys.rs"]
mod passkeys;
#[path = "../proxy.rs"]
mod proxy;
#[path = "../tls.rs"]
mod tls;
#[path = "../webcrypto.rs"]
mod webcrypto;

#[path = "../app_pins.rs"]
mod app_pins;
#[path = "../../../psinode-http/src/deployment_wire.rs"]
mod deployment_wire;
#[path = "../deployments.rs"]
mod deployments;
#[path = "../live_deployments.rs"]
mod live_deployments;
#[path = "../signed_deployments.rs"]
mod signed_deployments;
#[path = "../upgrade_dialog.rs"]
mod upgrade_dialog;
#[path = "../verified.rs"]
mod verified;
#[path = "../verified_common.rs"]
mod verified_common;
#[path = "../verified_deployment.rs"]
mod verified_deployment;
#[path = "../verified_fetch.rs"]
mod verified_fetch;
#[path = "../verified_folder.rs"]
mod verified_folder;
#[path = "../verified_site.rs"]
mod verified_site;
#[path = "../verified_transport.rs"]
mod verified_transport;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Window, WindowBuilder},
};
use wry::{NewWindowResponse, WebView, WebViewBuilder, WebViewBuilderExtDarwin, WebViewExtMacOS};

const HOST: &str = "pside.test";
const HOME: &str = "https://home.pside.test/";
const SUPERVISOR: &str = "https://supervisor.pside.test/sign-in.html";
const SIGNIN: &str = "https://supervisor.pside.test/sign-in.html?app=home&path=/";
const VAULT: &str = "https://vault.pside.test/passkey.html";
const BEGIN: &str = r#"
(()=>{
 if(window!==top||location.origin+location.pathname!=='https://supervisor.pside.test/sign-in.html')return;
 let n=0;const timer=setInterval(()=>{
   if(++n>140)return clearInterval(timer);
   const cont=[...document.querySelectorAll('button')].find(b=>b.offsetWidth&&b.textContent.trim()==='Continue as deskdev');
   if(cont){clearInterval(timer);return cont.click();}
   if(n<7||!__START__)return;const input=document.getElementById('start-name'),go=document.getElementById('start-other');
   if(!input?.offsetWidth||!go)return;
   input.value='deskdev';input.dispatchEvent(new Event('input',{bubbles:true}));
   if(go.offsetWidth&&!go.disabled){clearInterval(timer);go.click();}
 },160);
})();
"#;
const LOCAL_KEY: &str = r#"
(()=>{
 if(window!==top||location.origin+location.pathname!=='https://vault.pside.test/passkey.html')return;
 let n=0;const timer=setInterval(()=>{
   if(++n>140)return clearInterval(timer);
   const input=document.getElementById('sk-field'),go=document.getElementById('sk-go');
   if(!input?.offsetWidth){const b=document.getElementById('other-way');if(b?.offsetWidth)b.click();return;}
   if(!go||input.getAttribute('autocomplete')!=='off')return;
   input.type='password';input.value=__LOCAL_KEY__;input.dispatchEvent(new Event('input',{bubbles:true}));
   if(go.offsetWidth&&!go.disabled){clearInterval(timer);go.click();}
 },160);
})();
"#;
// Sign-in redirects through the Home shell. Wait for its account before
// entering a requested app. A later request supersedes any earlier timer.
const OPEN_LOCAL: &str = r#"
(()=>{
  if(window!==top||location.origin!=='https://home.pside.test')return;
  clearInterval(window.__psiOpenTimer);
  const target=__PATH__;
  let n=0;
  const timer=window.__psiOpenTimer=setInterval(()=>{
    if(++n>180)return clearInterval(timer);
    if(window.__home?.account==='deskdev'){
      clearInterval(timer);
      if(location.pathname!==target)location.replace(target);
    }
  },150);
})();
"#;

// Accept a canonical app name, never a URL or a path supplied by the editor.
// App origins also require a leading letter (shared-ui/lib/account-form.ts).
fn home_target(command: &str) -> Option<String> {
    home_destination(HOME, command)
}
// The selected network supplies the Home origin. Menu actions can only
// contribute an account name, never an origin or user-controlled URL.
const GITHUB_SETUP: &str = "app:github";
fn home_destination(home: &str, command: &str) -> Option<String> {
    if command == "home" {
        return Some(home.to_owned());
    }
    let account = command.strip_prefix("app:")?;
    (psibase::is_account_name(account)
        && account.starts_with(|c: char| c.is_ascii_lowercase())
        && !account.starts_with("x-"))
    .then(|| format!("{home}@{account}/"))
}
// Supervisor carries its path through Vault approval and /common/enter.
// Only a validated Home route reaches here. Its optional @name/ suffix
// contains no query delimiters or percent escapes.
fn sign_in_url(url: &str) -> String {
    format!(
        "{SIGNIN}{}",
        url.strip_prefix(HOME).expect("validated Home URL")
    )
}
fn home_shell(path: &str) -> bool {
    path == HOME || path.strip_prefix(HOME).is_some_and(|p| p.starts_with('@'))
}
fn opening_script(url: &str) -> String {
    let path = format!("/{}", url.strip_prefix(HOME).expect("validated Home URL"));
    OPEN_LOCAL.replace("__PATH__", &Value::String(path).to_string())
}
fn editor_base(url: &str) -> Option<&str> {
    let (base, token) = url.split_once("#workspace=")?;
    let port = base.strip_prefix("http://127.0.0.1:")?.strip_suffix('/')?;
    (!token.is_empty()
        && port
            .parse::<u16>()
            .is_ok_and(|n| n != 0 && n.to_string() == port))
    .then_some(base)
}
fn local_page(path: &str) -> bool {
    path == SUPERVISOR || path == VAULT || path.starts_with(HOME)
}
enum Msg {
    Start,
    Passkey(hosted_passkeys::Request),
    PasskeyReply(hosted_passkeys::Reply),
    HostedTimeout(usize),
    Deployment(live_deployments::Notice),
    DeploymentReload,
    Loaded(String),
    LoadTimeout,
    Ready(String),
    Chain(Value),
    Menu(String),
    HomeTarget(Option<HomeTarget>),
    Failure(String),
    End,
}
fn store(dir: &Path, name: &str) -> [u8; 16] {
    let digest = Sha256::digest(format!("PsiDE/{}/{}", dir.display(), name).as_bytes());
    digest[..16].try_into().unwrap()
}
const EMPTY_APP_LABEL: &str = "Select a Project to Open in Home";

#[derive(Debug, PartialEq)]
struct HomeTarget {
    label: String,
    target: String,
}
fn menu_target(message: &Value) -> Option<HomeTarget> {
    let target = message["target"].as_str()?;
    let (operation, account) = target.split_once(':')?;
    home_target(&format!("app:{account}"))?;
    let name = message["name"].as_str()?;
    if name.is_empty()
        || name.chars().count() > 64
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return None;
    }
    let label = match operation {
        "app" => format!("Open {name} in Home"),
        // The uninstalled project still requires confirmation in the build panel.
        "build" => format!("Build and Open {name} in Home…"),
        _ => return None,
    };
    Some(HomeTarget {
        label,
        target: target.into(),
    })
}

fn menu(proxy: EventLoopProxy<Msg>, hosted: bool) -> Option<(muda::Menu, muda::MenuItem)> {
    use muda::accelerator::{Accelerator, Code, CMD_OR_CTRL};
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem as Std, Submenu};
    let item = |id: &str, text: &str, k| {
        MenuItem::with_id(id, text, true, Some(Accelerator::new(CMD_OR_CTRL, k)))
    };
    let app = Submenu::with_items(
        "PsiDE",
        true,
        &[
            &item("network", "Change Network…", Code::Comma),
            &Std::separator(),
            &Std::hide(None),
            &Std::separator(),
            &item("quit", "Quit PsiDE", Code::KeyQ),
        ],
    )
    .ok()?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &Std::undo(None),
            &Std::redo(None),
            &Std::separator(),
            &Std::cut(None),
            &Std::copy(None),
            &Std::paste(None),
            &Std::select_all(None),
        ],
    )
    .ok()?;
    let open_app = item("show-app", EMPTY_APP_LABEL, Code::Digit3);
    open_app.set_enabled(false);
    let view = if hosted {
        Submenu::with_items(
            "Network",
            true,
            &[
                &item("show-home", "Open Home", Code::Digit2),
                &item("app-pins", "App Updates…", Code::KeyU),
                &Std::separator(),
                &item("reload", "Reload", Code::KeyR),
            ],
        )
    } else {
        Submenu::with_items(
            "Development",
            true,
            &[
                &item("editor", "Show Editor", Code::Digit1),
                &item("show-home", "Open Local Home", Code::Digit2),
                &open_app,
                &Std::separator(),
                &item("reload", "Reload", Code::KeyR),
                &item("inspector", "Web Inspector", Code::KeyI),
            ],
        )
    }
    .ok()?;
    let github = Submenu::new("GitHub", true);
    github
        .append(&MenuItem::with_id(
            GITHUB_SETUP,
            "Configure GitHub…",
            true,
            None,
        ))
        .ok()?;
    if !hosted {
        github
            .append(&MenuItem::with_id(
                "open-github",
                "Open from GitHub…",
                true,
                None,
            ))
            .ok()?;
    }
    let win = Submenu::with_items(
        "Window",
        true,
        &[&Std::minimize(None), &Std::fullscreen(None)],
    )
    .ok()?;
    let m = Menu::with_items(&[&app, &edit, &view, &github, &win]).ok()?;
    m.init_for_nsapp();
    let proxy = std::sync::Mutex::new(proxy);
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        if let Ok(p) = proxy.lock() {
            let _ = p.send_event(Msg::Menu(e.id().0.clone()));
        }
    })));
    Some((m, open_app))
}
fn show(w: &Window) {
    w.set_visible(true);
    w.set_minimized(false);
    w.set_focus();
}
fn allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        // WebKit uses these for its own empty frames. No other scheme
        // supplies pages to the local Home window.
        return matches!(url, "about:blank" | "about:srcdoc");
    };
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let name = authority.strip_suffix(":443").unwrap_or(&authority);
    let Some(subdomain) = name.strip_suffix(HOST).and_then(|s| s.strip_suffix('.')) else {
        return false;
    };
    name.len() <= 253
        && subdomain.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
fn attach_assistant(view: &WebView, port: u16) {
    unsafe extern "C" {
        fn pside_attach_assistant(view: *const objc2::runtime::AnyObject, port: u16);
    }
    let wk = view.webview();
    let object: &objc2::runtime::AnyObject = &wk;
    // SAFETY: the WKWebView is retained and we're on the main event loop.
    unsafe { pside_attach_assistant(object, port) };
}
fn make_home(
    target: &tao::event_loop::EventLoopWindowTarget<Msg>,
    dir: &Path,
    c: &Value,
    ipc: EventLoopProxy<Msg>,
    destination: &str,
) -> Result<(WebView, Window), String> {
    let win = WindowBuilder::new()
        .with_title("Home  •  PsiDE local chain")
        .with_inner_size(tao::dpi::LogicalSize::new(1460.0, 960.0))
        .build(target)
        .map_err(|e| e.to_string())?;
    let view = WebViewBuilder::new()
        .with_data_store_identifier(store(dir, c["chainId"].as_str().ok_or("Missing chain ID")?))
        .with_devtools(true)
        .with_navigation_handler(|url| allowed(&url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        // WebKit does not send a SharedWorker's first request to some of
        // our private service hosts through the page's TLS trust delegate.
        // Select Supervisor's in-frame client host only for this origin.
        .with_initialization_script_for_main_only(r#"
        if(location.origin==="https://supervisor.pside.test"&&location.pathname==="/host.html"){
          const u=new URL(location.href);u.searchParams.set("host","frame");history.replaceState(history.state,"",u);
        }
        "#,false)
        .with_on_page_load_handler(move |state,url|{
            let base=url.split(['?', '#']).next().unwrap_or("");
            if let wry::PageLoadEvent::Finished=state{
                if local_page(base) {
                    let _=ipc.send_event(Msg::Loaded(base.to_owned()));
                }
            }
        })
        .build(&win)
        .map_err(|e| e.to_string())?;
    let node_port = c["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .ok_or("Missing local port")?;
    let cert = fs::read(c["cert"].as_str().ok_or("Missing local certificate")?)
        .map_err(|e| e.to_string())?;
    let wk = view.webview();
    let object: &objc2::runtime::AnyObject = &wk;
    let addr = proxy::start(proxy::Route {
        name: HOST.to_owned(),
        node_port,
    })
    .map_err(|e| e.to_string())?;
    if !proxy::use_proxy(object, addr) || !tls::trust(object, cert, HOST, 443, false) {
        return Err("Cannot configure local WebKit trust.".into());
    }
    // The private development network has its own model channel. The handler
    // checks the actual calling frame and Home origin again for each request.
    unsafe extern "C" {
        fn pside_install_ai(view: *const objc2::runtime::AnyObject);
    }
    // SAFETY: the retained WKWebView is live, and we are on the UI thread.
    unsafe { pside_install_ai(object) };
    attach_assistant(&view, 0);
    let _ = webcrypto::install(object, webcrypto::master_key(dir)?, false);
    view.load_url(&sign_in_url(destination))
        .map_err(|e| e.to_string())?;
    Ok((view, win))
}
fn page(text: &str) -> String {
    format!("<!doctype html><meta charset='utf-8'><style>body{{background:#0e131a;color:#c5d5e6;font:15px -apple-system;display:grid;place-content:center;text-align:center;height:96vh}}h1{{font-size:32px;color:#8ef0c6}}p{{max-width:55ch;line-height:1.6}}</style><h1>Ψ  PsiDE</h1><p>{}</p>",text.replace('&',"&amp;").replace('<',"&lt;"))
}
fn main() {
    if let Err(e) = run() {
        eprintln!("PsiDE: {e}");
    }
}
fn run() -> Result<(), String> {
    unsafe {
        libc::umask(0o077);
    }
    let dir = std::env::var_os("PSIDE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap())
                .join("Library/Application Support/PsiDE Verified Preview")
        });
    if !dir.is_absolute() {
        return Err("Use an absolute application data path".into());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let events = EventLoopBuilder::<Msg>::with_user_event().build();
    let sender = events.create_proxy();
    let mut window: Option<WindowEvents> = None;
    // Run the native chooser once AppKit has finished launching. In particular
    // this makes the first dialog keyboard and VoiceOver accessible.
    events.run(move |event, target, flow| {
        if let Some(handler) = &mut window {
            handler(event, target, flow);
            return;
        }
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(tao::event::StartCause::Init) => {
                let _ = sender.send_event(Msg::Start);
            }
            Event::UserEvent(Msg::Start) => {
                match network::startup(&dir).and_then(|choice| match choice {
                    None => Ok(None),
                    Some(network::Mode::Hosted { authority, ai }) => {
                        network::hosted(target, sender.clone(), dir.clone(), authority, ai)
                            .map(Some)
                    }
                    Some(network::Mode::Development) => {
                        development(target, sender.clone(), dir.clone()).map(Some)
                    }
                }) {
                    Ok(Some(handler)) => window = Some(handler),
                    Ok(None) => *flow = ControlFlow::Exit,
                    Err(e) => {
                        eprintln!("PsiDE: {e}");
                        *flow = ControlFlow::Exit;
                    }
                }
            }
            _ => (),
        }
    })
}

type Target = tao::event_loop::EventLoopWindowTarget<Msg>;
type WindowEvents = Box<dyn FnMut(Event<'_, Msg>, &Target, &mut ControlFlow)>;

fn development(
    events: &Target,
    sender: EventLoopProxy<Msg>,
    dir: PathBuf,
) -> Result<WindowEvents, String> {
    let identity = tls::identity(&dir, HOST)?;
    if !identity.key_file.is_file()
        || !identity.certificate_file.is_file()
        || identity.certificate.is_empty()
    {
        return Err("Could not prepare the local TLS identity".into());
    }
    let prefix = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("Resources");
    let window = WindowBuilder::new()
        .with_title("PsiDE")
        .with_inner_size(tao::dpi::LogicalSize::new(1440., 920.))
        .with_min_inner_size(tao::dpi::LogicalSize::new(820., 590.))
        .build(events)
        .map_err(|e| e.to_string())?;
    let _menu = menu(sender.clone(), false);
    let mut active_target: Option<HomeTarget> = None;
    let loading = sender.clone();
    let origin = std::sync::Arc::new(std::sync::OnceLock::<String>::new());
    let allowed_origin = origin.clone();
    let editor_origin = origin.clone();
    let ipc = sender.clone();
    let editor = WebViewBuilder::new()
        .with_data_store_identifier(store(&dir, "ide"))
        .with_html(page("Opening your projects…"))
        .with_devtools(true)
        .with_navigation_handler(move |url| {
            url.starts_with("about:")
                || url.starts_with("data:")
                || url.starts_with("blob:")
                || allowed_origin.get().is_some_and(|s| url.starts_with(s))
        })
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_on_page_load_handler(move |state, _| {
            if let wry::PageLoadEvent::Started = state {
                let _ = loading.send_event(Msg::HomeTarget(None));
            }
        })
        .with_ipc_handler(move |req| {
            if !editor_origin
                .get()
                .is_some_and(|o| req.uri().to_string().starts_with(o))
            {
                return;
            }
            let command = req.body();
            if command == "quit-ready" || home_target(command).is_some() {
                let _ = ipc.send_event(Msg::Menu(command.clone()));
            } else if command.len() < 1024 {
                if let Ok(message) = serde_json::from_str::<Value>(command) {
                    if message["type"] == "homeTarget" {
                        let _ = ipc.send_event(Msg::HomeTarget(menu_target(&message)));
                    }
                }
            }
        })
        .build(&window)
        .map_err(|e| e.to_string())?;
    let mut child = Command::new(prefix.join("runtime/node"))
        .arg("--disable-warning=ExperimentalWarning")
        .arg(prefix.join("host/main.mjs"))
        .arg(&dir)
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = child.stdin.take();
    let pipe = child.stdout.take().unwrap();
    let send = sender.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let event = match msg["event"].as_str() {
                Some("editor") => Msg::Ready(msg["address"].as_str().unwrap_or("").to_owned()),
                Some("chain") => Msg::Chain(msg),
                Some("failed") => {
                    Msg::Failure(msg["message"].as_str().unwrap_or("Startup failed").into())
                }
                _ => continue,
            };
            let _ = send.send_event(event);
        }
        let _ = child.wait();
        let _ = send.send_event(Msg::End);
    });
    let mut local: Option<(WebView, Window)> = None;
    // This pipe never connects to web content. The per-chain test identity
    // goes only to a top-level Vault login, once during native sign-in.
    let mut connection: Option<Value> = None;
    let mut closing = false;
    let mut reopen = false;
    let mut pending = false;
    let mut queued: Option<String> = None;
    let mut destination: Option<String> = None;
    let mut submitted = false;
    let mut initial_load = false;
    Ok(Box::new(move |event, target, flow| {
        let _keep_menu = &_menu;
        *flow = ControlFlow::Wait;
        let command = match event {
            Event::UserEvent(Msg::Ready(url)) => {
                if let Some(base) = editor_base(&url) {
                    if origin.set(base.into()).is_ok() {
                        let port = base
                            .trim_end_matches('/')
                            .rsplit(':')
                            .next()
                            .unwrap()
                            .parse::<u16>()
                            .unwrap();
                        attach_assistant(&editor, port);
                        let _ = editor.load_url(&url);
                    }
                }
                return;
            }
            Event::UserEvent(Msg::LoadTimeout) => {
                if initial_load {
                    initial_load = false;
                    destination = None;
                    if let Some((v, w)) = &local {
                        w.set_title("Home  •  Connection failed");
                        let _=v.load_html(&page("Home did not respond. Check the local chain in PsiDE, then press ⌘2 to try again."));
                    }
                }
                return;
            }
            Event::UserEvent(Msg::Loaded(path)) => {
                initial_load = false;
                if let Some((_, w)) = &local {
                    w.set_title("Home  •  PsiDE local chain");
                }
                if let (Some((v, _)), Some(c), Some(url)) =
                    (&local, &connection, destination.as_deref())
                {
                    if v.url()
                        .ok()
                        .as_deref()
                        .and_then(|s| s.split(['?', '#']).next())
                        != Some(path.as_str())
                    {
                        return;
                    }
                    if path == SUPERVISOR {
                        let _ = v.evaluate_script(
                            &BEGIN.replace("__START__", if submitted { "false" } else { "true" }),
                        );
                    } else if path == VAULT && !submitted {
                        submitted = true;
                        let _ = v.evaluate_script(
                            &LOCAL_KEY.replace("__LOCAL_KEY__", &c["root"].to_string()),
                        );
                    } else if home_shell(&path) {
                        // Do not consume a queued request on /common/enter.
                        // A new destination may have arrived during sign-in.
                        if path != url {
                            let _ = v.evaluate_script(&opening_script(url));
                        }
                        destination = None;
                    }
                }
                return;
            }
            Event::UserEvent(Msg::Chain(c)) => {
                connection = Some(c);
                // Handle the pending request in order, before any newer
                // commands already waiting in the event queue.
                let Some(command) = queued.take() else {
                    return;
                };
                command
            }
            Event::UserEvent(Msg::Failure(s)) => {
                let _ = editor.load_html(&page(&s));
                return;
            }
            Event::UserEvent(Msg::End) => {
                if closing {
                    if reopen {
                        network::restart();
                    }
                    *flow = ControlFlow::Exit;
                } else {
                    let _=editor.load_html(&page("The local workspace stopped. Quit and reopen PsiDE. Check the log in the PsiDE application data folder."));
                    input = None;
                }
                return;
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if window_id == window.id() {
                    "quit".to_string()
                } else {
                    if let Some((_, w)) = &local {
                        w.set_visible(false)
                    }
                    show(&window);
                    return;
                }
            }
            Event::UserEvent(Msg::Menu(s)) if s == "network" && !closing && !pending => {
                match network::choose(&dir, true) {
                    Ok(Some(_)) => {
                        reopen = true;
                        "quit".to_string()
                    }
                    Ok(None) => return,
                    Err(e) => {
                        eprintln!("Cannot select network: {e}");
                        return;
                    }
                }
            }
            Event::UserEvent(Msg::HomeTarget(next)) => {
                if let Some((_, item)) = &_menu {
                    item.set_text(next.as_ref().map_or(EMPTY_APP_LABEL, |t| t.label.as_str()));
                    item.set_enabled(next.is_some());
                }
                active_target = next;
                return;
            }
            Event::UserEvent(Msg::Menu(s)) => s,
            _ => return,
        };
        match command.as_str() {
            "quit" if origin.get().is_some() && !pending && input.is_some() => {
                pending = true;
                let _ = editor.evaluate_script(
                    "if(window.psiQuit){window.psiQuit()}else{window.ipc.postMessage('quit-ready')}",
                );
                let again = sender.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    let _ = again.send_event(Msg::Menu("reset".into()));
                });
            }
            "reset" => {
                pending = false;
                reopen = false;
            }
            "quit" | "quit-ready" => {
                if input.is_none() {
                    if reopen {
                        network::restart();
                    }
                    *flow = ControlFlow::Exit;
                    return;
                }
                closing = true;
                window.set_title("PsiDE  •  Stopping local chain…");
                if let Some(mut pipe) = input.take() {
                    let _ = pipe.write_all(b"quit\n");
                }
            }
            "editor" => show(&window),
            "open-github" => {
                show(&window);
                let _ = editor
                    .evaluate_script(r#"if (!document.querySelector('dialog[open]')) document.querySelector('[data-start="github"]')?.click()"#);
            }
            "reload" | "inspector" => {
                let current = local
                    .as_ref()
                    .filter(|(_, w)| w.is_focused())
                    .map(|(v, _)| v)
                    .unwrap_or(&editor);
                if command == "reload" {
                    let _ = current.evaluate_script("location.reload()");
                } else {
                    current.open_devtools();
                }
            }
            "show-home" | "show-app" => {
                let script = if command == "show-app" {
                    let Some(active) = active_target.as_ref() else {
                        return;
                    };
                    // Check the menu's target again in the active editor before opening.
                    let arg = serde_json::json!(active.target);
                    format!("window.psiOpenLocal?.('app', {arg})")
                } else {
                    "window.psiOpenLocal?.('home')".to_string()
                };
                let _ = editor.evaluate_script(&script);
            }
            _ if command.starts_with("app:") || command == "home" => {
                let Some(url) = home_target(&command) else {
                    return;
                };
                if let Some((v, w)) = &local {
                    show(w);
                    if v.url().map_or(true, |s| {
                        s.is_empty() || s.starts_with("about:") || s.starts_with("data:")
                    }) {
                        let sign_in = sign_in_url(&url);
                        destination = Some(url);
                        submitted = false;
                        let _ = v.load_url(&sign_in);
                    } else if destination.is_some() {
                        destination = Some(url)
                    } else {
                        // Reuse the existing signed-in window, including when
                        // Home is currently inside a different app.
                        let _ = v.load_url(&url);
                    }
                } else if let Some(c) = &connection {
                    match make_home(target, &dir, c, sender.clone(), &url) {
                        Ok(pair) => {
                            destination = Some(url);
                            pair.1.set_title("Home  •  Connecting to this Mac…");
                            local = Some(pair);
                            initial_load = true;
                            let timer = sender.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(std::time::Duration::from_secs(18));
                                let _ = timer.send_event(Msg::LoadTimeout);
                            });
                        }
                        Err(e) => {
                            eprintln!("PsiDE: {e}");
                            window.set_title("PsiDE  •  Cannot open local Home");
                        }
                    }
                } else {
                    queued = Some(command);
                }
            }
            _ => (),
        }
    }))
}

#[cfg(test)]
mod desktop_tests {
    use super::*;

    #[test]
    fn private_navigation() {
        for url in [
            SIGNIN,
            HOME,
            "https://home.pside.test/@tickets/",
            VAULT,
            "https://home.pside.test:443/",
            "https://my-app.pside.test/",
            "https://x-home.deskdev.pside.test/",
        ] {
            assert!(allowed(url));
        }
        for url in [
            "http://home.pside.test/",
            "https://example.org/",
            "https://pside.test.example.org/",
            "https://other@home.pside.test/",
            "https://home.pside.test:8080/",
            "https://pside.test/",
            "https://.pside.test/",
            "https://app..pside.test/",
            "https://-bad.pside.test/",
            "https://bad-.pside.test/",
            "https://bad_host.pside.test/",
            "https://fakepside.test/",
            "blob:https://example.org/file",
            "data:text/html,example",
        ] {
            assert!(!allowed(url));
        }
    }

    #[test]
    fn private_proxy_tunnels_reserved_test_name_via_loopback() {
        use std::io::Read;
        use std::net::{Ipv4Addr, TcpListener, TcpStream};
        use std::time::Duration;

        let timeout = Some(Duration::from_secs(3));
        let backend = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let route = proxy::Route {
            name: HOST.to_owned(),
            node_port: backend.local_addr().unwrap().port(),
        };
        assert!(route.takes("home.pside.test:443"));
        let proxy = proxy::start(route).unwrap();
        assert!(proxy.ip().is_loopback());
        let mut client = TcpStream::connect(proxy).unwrap();
        client.set_read_timeout(timeout).unwrap();
        client
            .write_all(b"CONNECT home.pside.test:443 HTTP/1.1\r\nHost: home.pside.test:443\r\n\r\n")
            .unwrap();
        let mut reply = [0; b"HTTP/1.1 200 Connection Established\r\n\r\n".len()];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"HTTP/1.1 200 Connection Established\r\n\r\n");
        // A successful CONNECT must carry real bytes to this ephemeral socket.
        backend.set_nonblocking(true).unwrap();
        let (mut peer, address) = backend.accept().unwrap();
        assert!(address.ip().is_loopback());
        peer.set_nonblocking(false).unwrap();
        peer.set_read_timeout(timeout).unwrap();
        let mut data = [0; 4];
        client.write_all(b"ping").unwrap();
        peer.read_exact(&mut data).unwrap();
        assert_eq!(&data, b"ping");
        peer.write_all(b"pong").unwrap();
        client.read_exact(&mut data).unwrap();
        assert_eq!(&data, b"pong");
    }

    #[test]
    fn sign_in_preserves_private_home_destination() {
        assert_eq!(sign_in_url(HOME), SIGNIN);
        assert!(home_shell(HOME));
        for account in ["tickets", "my-app", "dev2"] {
            let target = home_target(&format!("app:{account}")).unwrap();
            let from = sign_in_url(&target);
            assert_eq!(from, format!("{SUPERVISOR}?app=home&path=/@{account}/"));
            assert!(allowed(&from) && home_shell(&target));
        }
        for intermediate in [
            SUPERVISOR,
            VAULT,
            "https://home.pside.test/common/enter",
            "https://other.pside.test/@tickets/",
        ] {
            assert!(!home_shell(intermediate));
        }
    }

    #[test]
    fn project_menu_has_a_visible_valid_destination() {
        let item = |name, target| menu_target(&serde_json::json!({"name":name, "target":target}));
        assert_eq!(
            item("Teams", "app:teamlab").unwrap().label,
            "Open Teams in Home"
        );
        assert_eq!(
            item("Teams", "build:teamlab").unwrap().label,
            "Build and Open Teams in Home…"
        );
        for (name, target) in [
            ("", ""),
            ("", "app:pwp"),
            ("Teams\n", "app:pwp"),
            ("Fake\u{202e}name", "app:pwp"),
            ("Teams", "other:teamlab"),
            ("Teams", "app:x-unsafe"),
            ("Teams", "app:foo/../pwp"),
        ] {
            assert!(item(name, target).is_none());
        }
    }

    #[test]
    fn app_destinations() {
        assert_eq!(home_target("home").as_deref(), Some(HOME));
        let github = home_target(GITHUB_SETUP).unwrap();
        assert_eq!(github, "https://home.pside.test/@github/");
        assert_eq!(sign_in_url(&github), format!("{SIGNIN}@github/"));
        assert_eq!(
            home_destination("https://home.verified.pside.test:8731/", GITHUB_SETUP).as_deref(),
            Some("https://home.verified.pside.test:8731/@github/")
        );
        for name in ["a", "tickets", "team-4", "abcdefghijklmnopqrstuvwx"] {
            let url = home_target(&format!("app:{name}")).unwrap();
            assert_eq!(url, format!("{HOME}@{name}/"));
            assert!(allowed(&url) && local_page(&url));
            assert!(opening_script(&url).contains(&format!(r#"const target="/@{name}/";"#)));
        }
        for bad in [
            "",
            "app",
            "home/",
            "app:",
            "app:123",
            "app:-x",
            "app:x-admin",
            "app:x-test",
            "app:a--b",
            "app:app-",
            "app:UPPER",
            "app:a+1",
            "app:foo/bar",
            "app://evil.test/",
            "app:app?x",
            "app:app#x",
            "app:foo%2f",
            "app:a b",
            "app:foo\n",
            "app:abcdefghijklmnopqrstuvwxy",
            "app:#kd3dk5or2biaa",
        ] {
            assert!(home_target(bad).is_none(), "{bad:?}");
        }
        assert!(local_page("https://home.pside.test/@previous/detail"));
        assert!(!local_page(
            "https://home.pside.test.example.org/@previous/"
        ));
    }

    #[test]
    fn editor_uses_only_the_announced_loopback_origin() {
        let good = "http://127.0.0.1:49180/#workspace=nonce";
        assert_eq!(editor_base(good), Some("http://127.0.0.1:49180/"));
        for bad in [
            "http://127.0.0.1:49180@evil.test/#workspace=x",
            "http://127.0.0.1:49180/#workspace=",
            "http://127.0.0.1:0/#workspace=n",
            "http://127.0.0.1:90000/#workspace=n",
            "https://other.test/#workspace=n",
        ] {
            assert_eq!(editor_base(bad), None);
        }
    }

    #[test]
    fn independent_website_data() {
        let path = Path::new("/caseA");
        assert_ne!(store(path, "ide"), store(path, "chain"));
        assert_ne!(store(path, "chain"), store(Path::new("/caseB"), "chain"));
        assert_eq!(store(path, "chain"), store(path, "chain"));
    }
}
