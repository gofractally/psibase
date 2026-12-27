//! Local notifications for the active window's Home. No push registration,
//! signing keys, URLs, or third-party notification provider are involved.
use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObject, ProtocolObject},
    AnyThread, DeclaredClass, MainThreadOnly,
};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSArray, NSBundle, NSError, NSNumber, NSObjectProtocol, NSString,
};
use objc2_user_notifications::{
    UNAuthorizationOptions as Options, UNAuthorizationStatus as Status,
    UNMutableNotificationContent, UNNotification, UNNotificationDefaultActionIdentifier,
    UNNotificationInterruptionLevel as Level, UNNotificationPresentationOptions as Presentation,
    UNNotificationRequest, UNNotificationResponse, UNNotificationSettings, UNNotificationSound,
    UNUserNotificationCenter as Center, UNUserNotificationCenterDelegate,
};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController,
    WKWebView,
};
use psio::pssz::{from_pssz, PsszPack, PsszUnpack};
use rand_core::{OsRng, RngCore};
use std::{ptr, ptr::NonNull, sync::Arc};

const STATUS: u8 = 0;
const PROMPT: u8 = 1;
const SHOW: u8 = 2;
const CLEAR: u8 = 3;

// Local WebKit ABI. Even a call to the raw handler must come from the
// correct frame and carry the capability held in the initialization closure.
#[derive(PsszPack, PsszUnpack)]
#[psio(definition_will_not_change)]
struct Command {
    token: [u8; 16],
    op: u8,
    quiet: bool,
    id: String,
    title: String,
    body: String,
}

fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn valid_text(s: &str, max: usize) -> bool {
    s.len() <= max
        && !s.trim().is_empty()
        && !s.chars().any(|c| {
            c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

impl Command {
    const MAX: usize = 30 + 128 + 100 + 300;

    fn parse(bytes: &[u8], token: &[u8; 16]) -> Option<Self> {
        if bytes.len() > Self::MAX || bytes.get(..16)? != token {
            return None;
        }
        let cmd = from_pssz::<Command>(bytes).ok()?;
        let empty = !cmd.quiet && cmd.title.is_empty() && cmd.body.is_empty();
        let valid = match cmd.op {
            STATUS | PROMPT => empty && cmd.id.is_empty(),
            SHOW => valid_id(&cmd.id) && valid_text(&cmd.title, 100) && valid_text(&cmd.body, 300),
            CLEAR => empty && valid_id(&cmd.id),
            _ => false,
        };
        valid.then_some(cmd)
    }

    fn read(body: &AnyObject, token: &[u8; 16]) -> Option<Self> {
        let values = body.downcast_ref::<NSArray>()?;
        if !(30..=Self::MAX).contains(&values.count()) {
            return None;
        }
        let mut bytes = Vec::with_capacity(values.count());
        for i in 0..values.count() {
            let n = values
                .objectAtIndex(i)
                .downcast::<NSNumber>()
                .ok()?
                .doubleValue();
            if n != n as u8 as f64 {
                return None;
            }
            bytes.push(n as u8);
        }
        Self::parse(&bytes, token)
    }

    fn request(&self, id: &NSString) -> Retained<UNNotificationRequest> {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&self.title));
        content.setBody(&NSString::from_str(&self.body));
        if self.quiet {
            content.setInterruptionLevel(Level::Passive);
        } else {
            content.setSound(Some(&UNNotificationSound::defaultSound()));
        }
        // The identifier, not a grouping/thread hint, replaces a prior notice.
        UNNotificationRequest::requestWithIdentifier_content_trigger(id, &content, None)
    }
}

#[derive(Clone)]
pub struct Bridge {
    origin: String,
    prefix: String,
    token: [u8; 16],
}

impl Bridge {
    pub fn for_window(home: &str, profile: [u8; 16]) -> Option<Self> {
        // Bare command-line executables have no notification identity. Asking
        // for the default notification center there can raise an exception.
        if !objc2::available!(macos = 12.0) || NSBundle::mainBundle().bundleIdentifier().is_none() {
            return None;
        }
        let origin = home.strip_suffix('/')?;
        if !origin
            .strip_prefix("https://home.")?
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
        {
            return None;
        }
        let mut token = [0u8; 16];
        OsRng.try_fill_bytes(&mut token).ok()?;
        Some(Self {
            origin: origin.to_owned(),
            prefix: format!("home.{}.", u128::from_le_bytes(profile)),
            token,
        })
    }

    pub fn script(&self) -> String {
        format!(
            "{}('{}', {:?});",
            include_str!("notifications.js"),
            self.origin,
            self.token
        )
    }

    fn trusted(&self, main: bool, scheme: &str, host: &str, port: isize, top_url: &str) -> bool {
        let origin = if matches!(port, 0 | 443) {
            format!("{scheme}://{host}")
        } else {
            format!("{scheme}://{host}:{port}")
        };
        main && origin == self.origin
            && top_url
                .strip_prefix(&self.origin)
                .is_some_and(|p| p.starts_with('/'))
    }

    // WebKit supplies both the sending frame and the currently displayed URL.
    fn receive(&self, msg: &WKScriptMessage) -> Option<Command> {
        // SAFETY: called on WebKit's main thread with the supplied WKScriptMessage.
        unsafe {
            let frame = msg.frameInfo();
            let origin = frame.securityOrigin();
            let url = msg.webView()?.URL()?.absoluteString()?;
            if !self.trusted(
                frame.isMainFrame(),
                &origin.protocol().to_string(),
                &origin.host().to_string(),
                origin.port(),
                &url.to_string(),
            ) {
                return None;
            }
            Command::read(&msg.body(), &self.token)
        }
    }

    pub fn click_script(&self, id: &str, current: &str) -> Option<String> {
        if !valid_id(id) || !current.strip_prefix(&self.origin)?.starts_with('/') {
            return None;
        }
        // Check the destination a second time in case navigation won the race.
        Some(format!("if(window===top && location.origin==='{}')window.dispatchEvent(new CustomEvent('psibase-notification-click',{{detail:'{id}'}}))",self.origin))
    }

    pub fn install(
        &self,
        webview: &WKWebView,
        click: impl Fn(String) + Send + Sync + 'static,
    ) -> Retained<Delegate> {
        let mtm = webview.mtm();
        let handler = mtm.alloc::<Handler>().set_ivars(self.clone());
        let delegate = Delegate::alloc().set_ivars(Click {
            prefix: self.prefix.clone(),
            click: Box::new(click),
        });
        // SAFETY: both classes directly extend NSObject. The content controller
        // retains its handler, but the notification center's delegate is weak.
        unsafe {
            let handler: Retained<Handler> = msg_send![super(handler), init];
            let delegate: Retained<Delegate> = msg_send![super(delegate), init];
            webview
                .configuration()
                .userContentController()
                .addScriptMessageHandlerWithReply_contentWorld_name(
                    ProtocolObject::from_ref(&*handler),
                    &WKContentWorld::pageWorld(mtm),
                    ns_string!("psibaseLocalNotice"),
                );
            Center::currentNotificationCenter()
                .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            delegate
        }
    }
}

type WebReply = dyn Fn(*mut AnyObject, *mut NSString);
type ResultText = Result<&'static str, &'static str>;

fn reply(block: &DynBlock<WebReply>, result: ResultText) {
    let text = NSString::from_str(result.unwrap_or_else(|e| e));
    let value = Retained::as_ptr(&text).cast_mut();
    match result {
        Ok(_) => block.call((value.cast(), ptr::null_mut())),
        Err(_) => block.call((ptr::null_mut(), value)),
    }
}

// Center completions may run on a private queue. Only the main thread can
// resolve a WebKit reply. Never block the center waiting for the event loop.
fn completion(block: &DynBlock<WebReply>, mtm: MainThreadMarker) -> impl Fn(ResultText) + 'static {
    let main = Arc::new(MainThreadBound::new(block.copy(), mtm));
    move |result| {
        let main = main.clone();
        DispatchQueue::main().exec_async(move || {
            main.get_on_main(|block| reply(block, result));
        });
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PsiBrowserNoticeHandler"]
    #[ivars = Bridge]
    struct Handler;

    unsafe impl NSObjectProtocol for Handler {}
    unsafe impl WKScriptMessageHandlerWithReply for Handler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn receive(
            &self,
            _controller: &WKUserContentController,
            msg: &WKScriptMessage,
            block: &DynBlock<WebReply>,
        ) {
            let bridge = self.ivars();
            let Some(cmd) = bridge.receive(msg) else {
                return reply(block, Err("Invalid notification request"));
            };
            let center = Center::currentNotificationCenter();
            let finish = completion(block, self.mtm());
            match cmd.op {
                STATUS => center.getNotificationSettingsWithCompletionHandler(&RcBlock::new(
                    move |settings: NonNull<UNNotificationSettings>| {
                        // SAFETY: the notification center lends us settings for this callback.
                        let status = unsafe { settings.as_ref() }.authorizationStatus();
                        finish(Ok(match status {
                            Status::Authorized | Status::Provisional => "granted",
                            Status::NotDetermined => "default",
                            _ => "denied",
                        }));
                    },
                )),
                PROMPT => center.requestAuthorizationWithOptions_completionHandler(
                    Options::Alert | Options::Sound,
                    &RcBlock::new(move |allowed: Bool, error: *mut NSError| {
                        finish(if !error.is_null() {
                            Err("Permission request failed")
                        } else if allowed.as_bool() {
                            Ok("granted")
                        } else {
                            Ok("denied")
                        });
                    }),
                ),
                SHOW => {
                    let id = NSString::from_str(&format!("{}{}", bridge.prefix, cmd.id));
                    center.addNotificationRequest_withCompletionHandler(
                        &cmd.request(&id),
                        Some(&RcBlock::new(move |error: *mut NSError| {
                            finish(if error.is_null() {
                                Ok("")
                            } else {
                                Err("Notification rejected")
                            });
                        })),
                    );
                }
                CLEAR => {
                    let id = NSString::from_str(&format!("{}{}", bridge.prefix, cmd.id));
                    let ids = NSArray::from_slice(&[&*id]);
                    center.removePendingNotificationRequestsWithIdentifiers(&ids);
                    center.removeDeliveredNotificationsWithIdentifiers(&ids);
                    reply(block, Ok(""));
                }
                _ => reply(block, Err("Unsupported notification operation")),
            }
        }
    }
);

pub(super) struct Click {
    prefix: String,
    click: Box<dyn Fn(String) + Send + Sync>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "PsiBrowserNoticeDelegate"]
    #[ivars = Click]
    pub(super) struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _center: &Center,
            notice: &UNNotification,
            done: &DynBlock<dyn Fn(Presentation)>,
        ) {
            let options = if notice.request().content().interruptionLevel() == Level::Passive {
                Presentation::List
            } else {
                Presentation::List | Presentation::Banner | Presentation::Sound
            };
            done.call((options,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn click(
            &self,
            _center: &Center,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            let state = self.ivars();
            // SAFETY: system constant valid throughout process lifetime.
            if *response.actionIdentifier() == *unsafe { UNNotificationDefaultActionIdentifier } {
                let key = response.notification().request().identifier().to_string();
                if let Some(id) = key.strip_prefix(&state.prefix).filter(|id| valid_id(id)) {
                    (state.click)(id.to_string());
                }
            }
            done.call(());
        }
    }
);

#[cfg(test)]
mod tests {
    use super::*;
    use psio::pssz::to_pssz;

    fn bridge() -> Bridge {
        Bridge {
            token: [7; 16],
            origin: "https://home.net.test:9143".into(),
            prefix: "home.42.".into(),
        }
    }

    fn show() -> Command {
        Command {
            token: bridge().token,
            op: SHOW,
            quiet: true,
            id: "n_1".into(),
            title: "Hi".into(),
            body: "2 ✓".into(),
        }
    }

    #[test]
    fn requires_exact_top_frame_and_active_home() {
        let mut b = bridge();
        let active = "https://home.net.test:9143/@example";
        assert!(b.trusted(true, "https", "home.net.test", 9143, active));
        for (main, scheme, host, port, top) in [
            (false, "https", "home.net.test", 9143, active),
            (true, "http", "home.net.test", 9143, active),
            (true, "https", "home.net.test", 0, active),
            (true, "https", "home.net.test.evil", 9143, active),
            (true, "https", "net.test", 9143, active),
            (
                true,
                "https",
                "home.net.test",
                9143,
                "https://home.net.test:9143@other/",
            ),
        ] {
            assert!(!b.trusted(main, scheme, host, port, top));
        }
        assert!(b
            .click_script("abc", active)
            .unwrap()
            .contains("detail:'abc'"));
        assert!(b.click_script("abc", "https://other.net.test/").is_none());
        assert!(b.click_script("';alert('", active).is_none());
        b.origin = "https://home.net.test".into();
        for p in [0, 443] {
            assert!(b.trusted(true, "https", "home.net.test", p, "https://home.net.test/"));
        }
    }

    #[test]
    fn webkit_byte_array_matches_pssz_and_rejects_other_window() {
        let mut bytes = vec![7; 16];
        bytes.extend([2, 1, 30, 0, 0, 0, 33, 0, 0, 0, 35, 0, 0, 0]);
        bytes.extend("n_1Hi2 ✓".as_bytes());
        assert_eq!(to_pssz(&show()), bytes);
        let values = bytes
            .iter()
            .map(|&v| NSNumber::new_u8(v))
            .collect::<Vec<_>>();
        let body = NSArray::from_retained_slice(&values);
        assert_eq!(Command::read(&body, &bridge().token).unwrap().body, "2 ✓");
        assert!(Command::read(&body, &[8; 16]).is_none());
        assert!(Command::read(ns_string!("nonbinary"), &bridge().token).is_none());
        bytes[17] = 2;
        assert!(Command::parse(&bytes, &bridge().token).is_none());
        bytes[17] = 1;
        bytes[18] = 200;
        assert!(Command::parse(&bytes, &bridge().token).is_none());
    }

    #[test]
    fn checks_action_shape_and_utf8_byte_limits() {
        let valid = |cmd: &Command| Command::parse(&to_pssz(cmd), &bridge().token).is_some();
        let mut cmd = show();
        cmd.title = "é".repeat(50);
        cmd.body = "a".repeat(300);
        cmd.id = "_-a.B".repeat(25);
        assert!(valid(&cmd));
        cmd.title.push('x');
        assert!(!valid(&cmd));
        cmd.title = "ok".into();
        cmd.body = "a".repeat(301);
        assert!(!valid(&cmd));
        for bad in ["", " ", "line\nbreak", "abc\u{202e}def"] {
            cmd.body = bad.into();
            assert!(!valid(&cmd));
        }
        assert!(!valid_id(&"x".repeat(129)));
        for id in ["", ":", "../x", "💡", "key\0"] {
            assert!(!valid_id(id));
        }
        cmd.op = CLEAR;
        assert!(!valid(&cmd));
        cmd.body.clear();
        cmd.title.clear();
        cmd.quiet = false;
        assert!(valid(&cmd));
        for op in [STATUS, PROMPT] {
            cmd.op = op;
            cmd.id = "unexpected".into();
            assert!(!valid(&cmd));
            cmd.id.clear();
            assert!(valid(&cmd));
        }
        cmd.op = 255;
        assert!(!valid(&cmd));
    }

    #[test]
    fn native_requests_reuse_identifier_and_make_updates_passive() {
        // Only construct requests. Never obtain a center, prompt or deliver.
        if !objc2::available!(macos = 12.0) {
            return;
        }
        let mut cmd = show();
        let id = ns_string!("home.42.n_1");
        cmd.quiet = false;
        let first = cmd.request(id);
        assert!(first.content().sound().is_some());
        assert!(first.trigger().is_none());
        cmd.quiet = true;
        cmd.body = "5 ✓".into();
        let updated = cmd.request(id);
        assert_eq!(first.identifier(), updated.identifier());
        assert_eq!(updated.content().body().to_string(), "5 ✓");
        assert_eq!(updated.content().interruptionLevel(), Level::Passive);
        assert!(updated.content().sound().is_none());
    }
}
