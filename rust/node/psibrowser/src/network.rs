//! Network selection precedes local TLS, node startup and access to the development account.
use super::*;
use serde_json::json;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Development,
    Hosted { authority: String, ai: bool },
}

const SETTINGS: &str = "networks.json";
const INVALID: &str = "Enter a network domain or HTTPS origin, such as mynetwork.tld or https://home.mynetwork.tld:8443. Leave out paths, account names and passwords.";

fn dns(name: &str) -> bool {
    name.len() <= 253
        && name.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

// Psibase requires distinct service origins. An IP address or path-based API
// endpoint cannot supply Home, Vault and Supervisor on sibling hostnames.
fn authority(input: &str) -> Result<String, String> {
    let text = input.trim().to_ascii_lowercase();
    let raw = text.strip_prefix("https://").unwrap_or(&text);
    let raw = raw.strip_suffix('/').unwrap_or(raw);
    let raw = raw.strip_prefix("home.").unwrap_or(raw);
    let (name, port) = match raw.split_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => (
            name,
            port.parse::<u16>()
                .ok()
                .filter(|p| *p != 0)
                .ok_or(INVALID)?,
        ),
        Some(_) => return Err(INVALID.into()),
        None => (raw, 443),
    };
    if !dns(name)
        || name.len() > 242
        || name.starts_with("home.")
        || !name.contains('.')
        || !name
            .rsplit('.')
            .next()
            .unwrap_or("")
            .bytes()
            .any(|b| b.is_ascii_alphabetic())
        || name == HOST
        || name.ends_with(".pside.test")
    {
        return Err(INVALID.into());
    }
    Ok(if port == 443 {
        name.to_owned()
    } else {
        format!("{name}:{port}")
    })
}

fn site<'a>(url: &'a str, network: &str) -> Option<&'a str> {
    let actual = url
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    let name = actual.strip_suffix(":443").unwrap_or(actual);
    if name != network {
        let service = name.strip_suffix(network)?.strip_suffix('.')?;
        if !dns(service) {
            return None;
        }
    }
    Some(name)
}

fn allowed_on(url: &str, network: &str) -> bool {
    matches!(url, "about:blank" | "about:srcdoc") || site(url, network).is_some()
}

fn mode(settings: &Value) -> Result<Mode, String> {
    match settings["mode"].as_str() {
        Some("local") => Ok(Mode::Development),
        Some("hosted") => Ok(Mode::Hosted {
            authority: authority(settings["endpoint"].as_str().ok_or(INVALID)?)?,
            ai: settings["ai"] == true,
        }),
        _ => Err("Select a network to continue.".into()),
    }
}

fn saved(dir: &Path) -> Value {
    fs::read(dir.join(SETTINGS))
        .ok()
        .and_then(|s| serde_json::from_slice::<Value>(&s).ok())
        .filter(|s| s.is_object())
        .unwrap_or_else(|| json!({}))
}

fn remember(dir: &Path, mode: &Mode, auto: bool, previous: &Value) -> Result<(), String> {
    let mut recent = Vec::<String>::new();
    let (kind, ai) = match mode {
        Mode::Development => ("local", false),
        Mode::Hosted { authority, ai } => {
            recent.push(authority.clone());
            ("hosted", *ai)
        }
    };
    for item in previous["recent"].as_array().into_iter().flatten().take(8) {
        if let Some(host) = item.as_str().and_then(|s| authority(s).ok()) {
            if recent.len() < 8 && !recent.contains(&host) {
                recent.push(host)
            }
        }
    }
    let settings =
        json!({"mode":kind,"endpoint":recent.first(),"ai":ai,"recent":recent,"auto":auto});
    let temp = dir.join(format!(".networks-{}", std::process::id()));
    fs::write(&temp, settings.to_string())
        .and_then(|_| fs::rename(temp, dir.join(SETTINGS)))
        .map_err(|e| e.to_string())
}

pub fn choose(dir: &Path, restart: bool) -> Result<Option<Mode>, String> {
    unsafe extern "C" {
        fn pside_pick_network(settings: *const c_char) -> *mut c_char;
    }
    let mut state = saved(dir);
    state["restart"] = json!(restart);
    loop {
        let raw = CString::new(state.to_string()).unwrap();
        // SAFETY: Called on the UI thread. The picker returns strdup storage or null on Cancel.
        let result = unsafe { pside_pick_network(raw.as_ptr()) };
        if result.is_null() {
            return Ok(None);
        }
        let data = unsafe { CStr::from_ptr(result) }.to_bytes().to_owned();
        unsafe { libc::free(result.cast()) };
        let choice: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        match mode(&choice) {
            Ok(picked) => {
                remember(dir, &picked, choice["auto"] == true, &state)?;
                return Ok(Some(picked));
            }
            Err(message) => {
                state["error"] = json!(message);
                state["mode"] = json!("hosted");
                state["endpoint"] = choice["endpoint"].clone();
                state["ai"] = json!(false);
            }
        }
    }
}

#[cfg(feature = "pside-webkit-test")]
pub fn startup(_dir: &Path) -> Result<Option<Mode>, String> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--network") || std::env::var_os("PSIDE_DATA_DIR").is_none() {
        return Err("Isolated WebKit tests require PSIDE_DATA_DIR and --network DOMAIN".into());
    }
    Ok(Some(Mode::Hosted {
        authority: authority(&args.next().ok_or(INVALID)?)?,
        ai: false,
    }))
}

#[cfg(not(feature = "pside-webkit-test"))]
pub fn startup(dir: &Path) -> Result<Option<Mode>, String> {
    let state = saved(dir);
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--local") => return Ok(Some(Mode::Development)),
        Some("--network") => {
            let host = authority(&args.next().ok_or(INVALID)?)?;
            return Ok(Some(Mode::Hosted {
                authority: host,
                ai: false,
            }));
        }
        Some("--choose-network") => (),
        arg if arg == Some("--resume-network") || state["auto"] == true => {
            if let Ok(selected) = mode(&state) {
                return Ok(Some(selected));
            }
        }
        _ => (),
    }
    choose(dir, false)
}

pub fn restart() {
    if let Err(e) =
        std::env::current_exe().and_then(|exe| Command::new(exe).arg("--resume-network").spawn())
    {
        eprintln!("Reopen PsiDE to use the new network: {e}");
    }
}

const OPEN_RELEASE: &str = "https://restart.invalid/verified-update";

/// Never switch code within a running document. Replace the entire verified
/// process, keeping the same network selection and its saved high-water mark.
fn reopen(authority: &str, ai: bool) -> String {
    use std::os::unix::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else {
        return "Please quit and reopen PsiDE.".into();
    };
    let mut cmd = Command::new(exe);
    if ai {
        cmd.arg("--resume-network");
    } else {
        cmd.arg("--network").arg(authority);
    }
    let e = cmd.exec();
    format!("Could not reopen this network. {e}")
}

fn deployment_page(account: &str) -> String {
    let name = match account {
        "appstore" => "App Store",
        "home" => "Home",
        "supervisor" => "Supervisor",
        "vault" => "Vault",
        "common-api" => "Common API",
        other => other,
    };
    let name = name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let safe = account
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>Deployment changed</title>
<style>
*{{box-sizing:border-box}}body{{margin:0;background:#101216;color:#f6f7fa;min-height:100vh;display:grid;place-items:center;font:16px -apple-system,system-ui,sans-serif}}
main{{width:min(90vw,510px);padding:40px 22px}}header{{font-weight:600;display:flex;gap:12px;align-items:center;font-size:15px;color:#bfc7d7}}
b{{font:600 27px Georgia;background:#29234d;color:#c6b8ff;display:grid;width:42px;height:42px;place-items:center;border-radius:13px}}
h1{{font-size:clamp(27px,4vw,35px);margin:32px 0 14px;letter-spacing:-.8px;overflow-wrap:anywhere}}
p{{line-height:1.55;color:#bec4d0;margin:0 0 28px}}a{{display:inline-block;padding:13px 20px;background:#a8adff;color:#151734;border-radius:10px;text-decoration:none;font-weight:650}}
a:focus-visible{{outline:3px solid white;outline-offset:4px}}small{{color:#afb6c7;margin-left:16px}}code{{font-size:14px;color:#dde0ed}}
</style><main><header><b>Ψ</b> PsiDE · Deployment verification</header>
<h1>{name} changed</h1><p>A signed block confirms the deployment for <code>{safe}</code> changed. PsiDE paused this session to keep the old and new code separate. Reopen Home to verify the current release.</p>
<a href="{OPEN_RELEASE}">Reopen Home</a><small>⌘R</small></main></html>"#
    )
}

pub fn hosted(
    events: &Target,
    proxy: EventLoopProxy<Msg>,
    dir: PathBuf,
    authority: String,
    ai: bool,
) -> Result<WindowEvents, String> {
    #[cfg(feature = "pside-webkit-test")]
    let ai = {
        let _ = ai;
        false
    };
    let notify = proxy.clone();
    let verified = verified::open(&authority, &dir, move |event| {
        let _ = notify.send_event(Msg::Deployment(event));
    });
    let (network, profile) = match &verified {
        Ok(v) => (v.root.clone(), v.fingerprint.as_str()),
        Err(_) => ("blocked.pside.test".to_owned(), "blocked"),
    };
    let home = format!("https://home.{network}/");
    let root = format!("https://{network}");
    let title = format!("Home  •  {authority}  •  File verification on");
    let window = WindowBuilder::new()
        .with_title(&format!("Connecting to {authority}…"))
        .with_inner_size(tao::dpi::LogicalSize::new(1420., 920.))
        .build(events)
        .map_err(|e| e.to_string())?;
    let _menu = menu(proxy.clone(), true);
    let reopen_proxy = proxy.clone();
    let nav = network.clone();
    let updates = proxy.clone();
    let builder = WebViewBuilder::new();
    #[cfg(not(feature = "pside-webkit-test"))]
    let builder = if verified.is_ok() {
        builder.with_data_store_identifier(store(&dir, &format!("verified/{root}/{profile}")))
    } else {
        // Refusal never opens the trusted profile or installs native bridges.
        builder.with_incognito(true)
    };
    #[cfg(feature = "pside-webkit-test")]
    let builder = {
        let _ = profile;
        builder.with_incognito(true)
    };
    let builder = builder
        .with_navigation_handler(move |url| {
            if url == OPEN_RELEASE {
                let _ = reopen_proxy.send_event(Msg::DeploymentReload);
                return false;
            }
            allowed_on(&url, &nav)
        })
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_on_page_load_handler(move |event, url| {
            if let wry::PageLoadEvent::Finished = event {
                let _ = updates.send_event(Msg::Loaded(url));
            }
        });
    // Use Home's frame host for the native channel. A SharedWorker has no WK handler.
    let builder = if ai && verified.is_ok() {
        builder.with_initialization_script_for_main_only(format!(
        "if(location.origin==='https://supervisor.{network}'&&location.pathname==='/host.html'){{const u=new URL(location.href);u.searchParams.set('host','frame');history.replaceState(history.state,'',u);}}"
    ),false)
    } else {
        builder
    };
    #[cfg(not(feature = "pside-webkit-test"))]
    let builder = if verified.is_ok() {
        hosted_passkeys::configure(builder, proxy.clone(), &network)
    } else {
        builder
    };
    let view = builder.build(&window).map_err(|e| e.to_string())?;
    let attached = verified
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|v| v.transport.attach(&view.webview()));
    // WebKit otherwise tries to reopen an application-scoped WebCrypto
    // Keychain entry on each ad hoc rebuild. This test binary has neither
    // persistent storage nor the native passkey handler. Never use a disk key.
    #[cfg(feature = "pside-webkit-test")]
    let attached = attached.and_then(|()| {
        use rand_core::RngCore;
        let mut key = vec![0u8; 16];
        rand_core::OsRng.fill_bytes(&mut key);
        webcrypto::install(&view.webview(), key, true)
            .then_some(())
            .ok_or_else(|| "Cannot isolate the WebKit test key".to_string())
    });
    if ai && attached.is_ok() {
        unsafe extern "C" {
            fn pside_install_hosted_ai(
                view: *const objc2::runtime::AnyObject,
                origin: *const c_char,
            );
        }
        let wk = view.webview();
        let object: &objc2::runtime::AnyObject = &wk;
        let origin = CString::new(root).unwrap();
        // SAFETY: the view is retained, and the bridge copies the selected HTTPS origin.
        unsafe { pside_install_hosted_ai(object, origin.as_ptr()) };
    }
    let mut loading = attached.is_ok();
    let mut outdated = false;
    let mut paused = false;
    let mut attempt = 0usize;
    let connect = |id: usize, view: &WebView, proxy: &EventLoopProxy<Msg>, home: &str| {
        let timer = proxy.clone();
        let _ = view.load_url(&home);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(20));
            let _ = timer.send_event(Msg::HostedTimeout(id));
        });
    };
    if let Err(e) = &attached {
        eprintln!("PsiDE verification stopped: {e}");
        window.set_title(&format!("Verification stopped  •  {authority}"));
        let _ = view.load_html(&page(&format!(
            "Could not verify {authority}. {e} Press ⌘, to change networks."
        )));
    } else {
        connect(attempt, &view, &proxy, &home);
    }
    Ok(Box::new(move |event, _, flow| {
        let _keep_transport = &verified;
        let _keep_menu = &_menu;
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            Event::UserEvent(Msg::Deployment(notice)) if attached.is_ok() && !outdated => {
                use live_deployments::Notice;
                match notice {
                    Notice::Updated(name) if !paused => {
                        window.set_title(&format!("{name} updated automatically  •  {authority}"));
                    }
                    Notice::Updated(_) => (),
                    Notice::Review(request) => {
                        if !paused {
                            if let Ok(host) = &verified {
                                request.show(&authority, &network, host.initial_realm.as_deref())
                            }
                        }
                    }
                    Notice::Offline => {
                        paused = true;
                        window.set_title(&format!(
                            "Reconnecting  •  {authority}  •  Verification paused"
                        ));
                    }
                    Notice::Online => {
                        paused = false;
                        window.set_title(&title)
                    }
                    Notice::Changed(name) => {
                        outdated = true;
                        loading = false;
                        window.set_title(&format!("Deployment changed  •  {authority}"));
                        let _ = view.load_html(&deployment_page(&name));
                    }
                }
            }
            Event::UserEvent(Msg::DeploymentReload) if outdated => {
                window.set_title(&reopen(&authority, ai));
            }
            Event::UserEvent(Msg::Loaded(url)) if !paused && !outdated => {
                if let Some(origin) = site(&url, &network) {
                    loading = false;
                    if origin == format!("home.{network}") {
                        window.set_title(&title)
                    } else {
                        window.set_title(&format!(
                            "{}  •  File verification on",
                            origin.replace(&network, &authority)
                        ))
                    }
                }
            }
            Event::UserEvent(Msg::HostedTimeout(id)) if loading && id == attempt => {
                window.set_title(&format!("Cannot connect  •  {authority}"));
                let _=view.load_html(&page(&format!("Could not verify {authority}. Check the observer and network connection. Press ⌘R to retry or ⌘, to change networks.")));
            }
            Event::UserEvent(Msg::Passkey(req)) if !outdated && !paused => {
                if let Ok(host) = &verified {
                    hosted_passkeys::handle(&view, proxy.clone(), req, host.vault_realm.clone())
                }
            }
            Event::UserEvent(Msg::PasskeyReply(ans)) if !outdated && !paused => {
                hosted_passkeys::reply(&view, ans)
            }
            Event::UserEvent(Msg::Menu(cmd)) => match cmd.as_str() {
                "quit" => *flow = ControlFlow::Exit,
                "network" => match choose(&dir, true) {
                    Ok(Some(_)) => {
                        restart();
                        *flow = ControlFlow::Exit
                    }
                    Err(e) => eprintln!("Cannot select network: {e}"),
                    _ => (),
                },
                "app-pins" => match &verified {
                    Ok(host) if !outdated && !paused => {
                        if let Err(error) = host.manage(&authority) {
                            upgrade_dialog::message("Could not change app updates", &error);
                        }
                    }
                    _ => upgrade_dialog::message(
                        "App updates unavailable",
                        "Reopen the verified network before changing your app settings.",
                    ),
                },
                "reload" | "show-home" | GITHUB_SETUP
                    if outdated
                        || paused
                        || attached.is_err()
                        || verified.as_ref().is_ok_and(|v| v.pins.deferred()) =>
                {
                    window.set_title(&reopen(&authority, ai));
                }
                "reload" if !loading => {
                    let _ = view.evaluate_script("location.reload()");
                }
                "reload" | "show-home" | GITHUB_SETUP => {
                    window.set_title(&format!("Connecting to {authority}…"));
                    loading = true;
                    attempt += 1;
                    let destination = if cmd == GITHUB_SETUP {
                        home_destination(&home, GITHUB_SETUP).expect("built-in GitHub account")
                    } else {
                        home.clone()
                    };
                    connect(attempt, &view, &proxy, &destination);
                }
                _ => (),
            },
            _ => (),
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_update_page_has_no_remote_code() {
        let page = deployment_page("appstore");
        assert!(page.contains("App Store changed") && page.contains(OPEN_RELEASE));
        assert!(!page.contains("<script"));
        assert!(!deployment_page("<img>").contains("<img>"));
    }
    #[test]
    fn normalize() {
        for raw in ["Some.Chain", "https://HOME.some.chain:443/", "some.chain/"] {
            assert_eq!(authority(raw).unwrap(), "some.chain")
        }
        assert_eq!(
            authority("https://tix31.localhost:9657").unwrap(),
            "tix31.localhost:9657"
        );
        for bad in [
            "",
            "http://test.chain",
            "pside.test",
            "home.pside.test",
            "abc.pside.test:8888",
            "host",
            "home.home.host.com",
            "test.net#x",
            "a.b:0",
            "a.b:65536",
            "127.0.0.1",
            "a.b/evil",
            "a.b?c",
            "https://a.b@c.d",
            "file:///tmp",
            "a.b\\c.d",
            "a..b",
            "-a.b",
            "a.b:80:90",
            "a.b%2fc",
        ] {
            assert!(authority(bad).is_err(), "{bad}")
        }
    }
    #[test]
    fn routing() {
        for url in [
            "https://my.net:8443",
            "https://home.my.net:8443/",
            "https://vault.my.net:8443/passkey.html",
            "about:blank",
        ] {
            assert!(allowed_on(url, "my.net:8443"))
        }
        for url in [
            "https://my.net:8443.evil/",
            "https://badmy.net:8443/",
            "https://other.net@my.net:8443/",
            "https://home.my.net:8443@foo/",
            "http://home.my.net:8443",
            "https://vault.my.net/",
            "https://home.pside.test/",
            "javascript:alert(1)",
        ] {
            assert!(!allowed_on(url, "my.net:8443"), "{url}")
        }
    }
    #[test]
    fn separate_storage_and_preference() {
        let dir = std::env::temp_dir().join(format!("pside-pref-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let a = store(&dir, "hosted/https://my.net");
        for other in [
            "ide",
            "local",
            "hosted/https://my.net:9876",
            "hosted/https://other.net",
        ] {
            assert_ne!(a, store(&dir, other))
        }
        let target = Mode::Hosted {
            authority: "my.net".into(),
            ai: true,
        };
        remember(&dir, &target, true, &json!({})).unwrap();
        assert_eq!(mode(&saved(&dir)).unwrap(), target);
        remember(&dir, &Mode::Development, false, &saved(&dir)).unwrap();
        assert_eq!(saved(&dir)["ai"], false);
        assert_eq!(saved(&dir)["recent"], json!(["my.net"]));
        assert_eq!(mode(&saved(&dir)).unwrap(), Mode::Development);
        fs::remove_dir_all(dir).unwrap();
    }
}
