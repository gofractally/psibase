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
    let verified = verified::open(&authority, &dir);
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
    let nav = network.clone();
    let updates = proxy.clone();
    let builder = WebViewBuilder::new();
    #[cfg(not(feature = "pside-webkit-test"))]
    let builder =
        builder.with_data_store_identifier(store(&dir, &format!("verified/{root}/{profile}")));
    #[cfg(feature = "pside-webkit-test")]
    let builder = {
        let _ = profile;
        builder.with_incognito(true)
    };
    let builder = builder
        .with_navigation_handler(move |url| allowed_on(&url, &nav))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_on_page_load_handler(move |event, url| {
            if let wry::PageLoadEvent::Finished = event {
                let _ = updates.send_event(Msg::Loaded(url));
            }
        });
    // Use Home's frame host for the native channel. A SharedWorker has no WK handler.
    let builder = if ai {
        builder.with_initialization_script_for_main_only(format!(
        "if(location.origin==='https://supervisor.{network}'&&location.pathname==='/host.html'){{const u=new URL(location.href);u.searchParams.set('host','frame');history.replaceState(history.state,'',u);}}"
    ),false)
    } else {
        builder
    };
    #[cfg(not(feature = "pside-webkit-test"))]
    let builder = hosted_passkeys::configure(builder, proxy.clone(), &network);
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
            Event::UserEvent(Msg::Loaded(url)) => {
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
            Event::UserEvent(Msg::Passkey(req)) => {
                hosted_passkeys::handle(&view, proxy.clone(), req)
            }
            Event::UserEvent(Msg::PasskeyReply(ans)) => hosted_passkeys::reply(&view, ans),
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
                "reload" | "show-home" if attached.is_err() => (),
                "reload" if !loading => {
                    let _ = view.evaluate_script("location.reload()");
                }
                "reload" | "show-home" => {
                    window.set_title(&format!("Connecting to {authority}…"));
                    loading = true;
                    attempt += 1;
                    connect(attempt, &view, &proxy, &home);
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
