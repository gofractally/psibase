use super::*;

const WALLET: u64 = 11;
const CHAT: u64 = 12;

fn limits() -> Limits {
    Limits::default()
}

fn service() -> ServiceNow {
    ServiceNow {
        used: 0,
        refused_until: 0,
        minute_end: 60_000,
    }
}

fn full() -> Bucket {
    Bucket::full(0, &limits())
}

fn waiting(app: u64, due: u64, now: bool) -> Waiting {
    Waiting { app, due, now }
}

fn app(app: u64) -> AppNow {
    AppNow {
        app,
        held: false,
        quiet: false,
        quiet_used: false,
        share: 0,
    }
}

// ---- a notice's id ---------------------------------------------------------

/// The dock computes the same id from what its socket carried: the
/// vector the README gives it.
#[test]
fn a_notices_id_is_the_readme_s_vector() {
    let key = NoticeKey {
        block: 102,
        service: 0x1234_5678_9abc_def0,
        r#type: 0x4500_0000_0000_0008,
        data: b"named".to_vec(),
    };
    let packed = psio::to_pssz(&key);
    // The size of the fixed part; the three numbers, little end first;
    // where the data begins, counted from the fixed part's start; the
    // data, to the end.
    let hex: String = packed.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
        "18000000\
         66000000\
         f0debc9a78563412\
         0800000000000045\
         18000000\
         6e616d6564"
    );
    assert_eq!(id_text(&notice_id(&key)), "gHXk9z3X3wgRR3fmiGg8rg");
    let id = notice_id(&key);
    assert_eq!(id[..], sha256(&packed)[..16]);
    let text = id_text(&id);
    assert_eq!(text.len(), 22);
    assert_eq!(id_of_text(&text), Some(id));
    // Another block, another notice; the same bytes of one block, one notice.
    assert_ne!(
        notice_id(&NoticeKey {
            block: 103,
            ..key.clone()
        }),
        id
    );
    assert_eq!(notice_id(&key.clone()), id);
}

#[test]
fn an_id_has_one_spelling() {
    let id = [7u8; 16];
    let text = id_text(&id);
    assert_eq!(id_of_text(&text), Some(id));
    assert_eq!(id_of_text(&format!("{text}=")), None);
    assert_eq!(id_of_text(&text[..21]), None);
    assert_eq!(id_of_text("count.wallet"), None);
    // (The last character holds four bits that are not the id's: only the
    // spelling whose spare bits are zero is an id.)
    let mut other = text.clone().into_bytes();
    let last = other.len() - 1;
    other[last] = if other[last] == b'A' { b'B' } else { b'A' };
    let other = String::from_utf8(other).unwrap();
    if b64::decode(&other).is_some_and(|bytes| bytes == id) {
        assert_eq!(id_of_text(&other), None);
    }
}

// ---- a device --------------------------------------------------------------

#[test]
fn a_device_proves_itself_with_its_id_and_its_secret() {
    let secret = [9u8; SECRET_LEN];
    let proof = format!("{}.{}", device_text(0xabc), b64::encode(&secret));
    assert_eq!(device_text(0xabc), "0000000000000abc");
    assert_eq!(device_proof(&proof), Some((0xabc, secret)));
    assert_eq!(
        device_authorization(&format!("Device {proof}")),
        Some((0xabc, secret))
    );
    assert_eq!(device_authorization(&format!("Bearer {proof}")), None);
    assert_eq!(device_authorization(&proof), None);
    // An id is 16 lower-case hex digits; a secret is 32 bytes.
    assert_eq!(device_of_text("0000000000000ABC"), None);
    assert_eq!(device_of_text("abc"), None);
    assert_eq!(device_of_text("+000000000000abc"), None);
    assert_eq!(secret_of_text(&b64::encode(&[9u8; 31])), None);
    assert_eq!(secret_of_text(&b64::encode(&[9u8; 33])), None);
    assert_eq!(device_proof("0000000000000abc"), None);
}

// ---- a push address --------------------------------------------------------

#[test]
fn a_push_address_is_plainly_a_host_and_a_path() {
    let fcm = Endpoint::parse("https://fcm.googleapis.com/fcm/send/abc:DEF_-123").unwrap();
    assert!(fcm.secure);
    assert_eq!(fcm.host, "fcm.googleapis.com");
    assert_eq!(fcm.port, None);
    assert_eq!(fcm.target, "/fcm/send/abc:DEF_-123");
    assert_eq!(fcm.audience(), "https://fcm.googleapis.com");

    let windows = Endpoint::parse("https://DB5P.Notify.Windows.com/w/?token=Ab%2Fc").unwrap();
    assert_eq!(windows.host, "db5p.notify.windows.com");
    assert_eq!(windows.target, "/w/?token=Ab%2Fc");

    let local = Endpoint::parse("http://127.0.0.1:9109/push/7").unwrap();
    assert!(!local.secure);
    assert_eq!(local.authority(), "127.0.0.1:9109");
    assert_eq!(local.audience(), "http://127.0.0.1:9109");
    assert_eq!(Endpoint::parse("https://push.example").unwrap().target, "/");

    for refused in [
        "ftp://fcm.googleapis.com/x",
        "fcm.googleapis.com/x",
        "https://user:pw@fcm.googleapis.com/x",
        "https://user@fcm.googleapis.com/x",
        "https://[::1]/x",
        "https:///x",
        "https://fcm.googleapis.com:/x",
        "https://fcm.googleapis.com:99999/x",
        "https://fcm.googleapis.com:80a/x",
        "https://fcm..googleapis.com/x",
        "https://-fcm.googleapis.com/x",
        "https://fcm.googleapis.com/x#y",
        "https://fcm.googleapis.com/x y",
        "https://fcm.googleapis.com/x\ny",
        "https://fcm.googleapis.com/x\\y",
        "https://fcm.googleapis.com/\u{e9}",
        "https://fcm.googleapis.com\"/x",
    ] {
        assert_eq!(Endpoint::parse(refused), None, "{refused}");
    }
    let long = format!("https://fcm.googleapis.com/{}", "a".repeat(ENDPOINT_MAX));
    assert_eq!(Endpoint::parse(&long), None);
}

#[test]
fn a_host_is_a_push_service_s_by_its_whole_name_or_a_name_under_it() {
    let services: Vec<String> = SERVICES.iter().map(|s| s.to_string()).collect();
    for host in [
        "fcm.googleapis.com",
        "updates.push.services.mozilla.com",
        "web.push.apple.com",
        "db5p.notify.windows.com",
    ] {
        assert!(known(host, &services), "{host}");
    }
    for host in [
        "evilfcm.googleapis.com.example",
        "notfcm.googleapis.com.evil.example",
        "xfcm.googleapis.com",
        "googleapis.com",
        "apple.com",
        "127.0.0.1",
        "",
    ] {
        assert!(!known(host, &services), "{host}");
    }
    assert!(known("127.0.0.1", &["127.0.0.1".to_string()]));
    assert!(!known("fcm.googleapis.com", &[]));
    assert!(!known("fcm.googleapis.com", &[String::new()]));
    // ONE SERVICE, WHATEVER HOST OF IT IS NAMED: what is counted for a
    // push service cannot be spread over names under it.
    for host in ["db5p.notify.windows.com", "a.b.notify.windows.com"] {
        assert_eq!(
            service_of(host, &services).as_deref(),
            Some("notify.windows.com"),
            "{host}"
        );
    }
    assert_eq!(service_of("apple.com", &services), None);
    // (Of two names of the list a host is under, the longer.)
    let two = ["example.com".to_string(), "Push.Example.com".to_string()];
    assert_eq!(
        service_of("a.push.example.com", &two).as_deref(),
        Some("push.example.com")
    );
    assert_eq!(
        service_of("a.example.com", &two).as_deref(),
        Some("example.com")
    );
}

#[test]
fn a_contact_is_a_mailbox_or_a_page() {
    assert!(contact_allowed("mailto:ops@psinet.example"));
    assert!(contact_allowed("https://psinet.example/contact"));
    assert!(!contact_allowed("ops@psinet.example"));
    assert!(!contact_allowed("http://psinet.example"));
    assert!(!contact_allowed("mailto:a\"b@psinet.example"));
    assert!(!contact_allowed("mailto:a b@psinet.example"));
    assert!(!contact_allowed("mailto:a\\b@psinet.example"));
}

// ---- the signed wake-up ----------------------------------------------------

/// The wake-up's authorization, checked as a push service checks it: the
/// token's signature under the key the header names, made out to the
/// service, not yet expired, with somebody to write to.
#[test]
fn a_wake_up_s_signature_verifies_under_the_key_it_names() {
    use p256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
    use p256::ecdsa::{Signature, SigningKey, VerifyingKey};

    let secret = SigningKey::from_slice(&[0x42u8; 32]).unwrap();
    let point: [u8; 65] = secret
        .verifying_key()
        .to_encoded_point(false)
        .as_bytes()
        .try_into()
        .unwrap();
    // The key as the node's vault gives it.
    let mut der = vec![
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    der.extend_from_slice(&point);
    assert_eq!(vapid::point_of_spki(&der), Some(point));
    assert_eq!(vapid::point_of_spki(&der[1..]), None);
    assert_eq!(vapid::point_of_spki(&der[..90]), None);

    let endpoint = Endpoint::parse("https://fcm.googleapis.com/fcm/send/abc").unwrap();
    let input = vapid::signing_input(
        &endpoint.audience(),
        1_800_000_000,
        "mailto:ops@psinet.example",
    );
    let signature: Signature = secret.sign_prehash(&vapid::digest(&input)).unwrap();
    let header = vapid::authorization(&input, &signature.to_bytes(), &point);

    // As the push service reads it.
    let rest = header.strip_prefix("vapid t=").unwrap();
    let (token, key) = rest.split_once(", k=").unwrap();
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(
        String::from_utf8(b64::decode(parts[0]).unwrap()).unwrap(),
        r#"{"typ":"JWT","alg":"ES256"}"#
    );
    assert_eq!(
        String::from_utf8(b64::decode(parts[1]).unwrap()).unwrap(),
        r#"{"aud":"https://fcm.googleapis.com","exp":1800000000,"sub":"mailto:ops@psinet.example"}"#
    );
    let key = VerifyingKey::from_sec1_bytes(&b64::decode(key).unwrap()).unwrap();
    let signed = format!("{}.{}", parts[0], parts[1]);
    let signature = Signature::from_slice(&b64::decode(parts[2]).unwrap()).unwrap();
    key.verify_prehash(&sha256(signed.as_bytes()), &signature)
        .unwrap();
    // Made out to another service, it does not verify.
    let other = vapid::signing_input(
        "https://web.push.apple.com",
        1_800_000_000,
        "mailto:ops@psinet.example",
    );
    assert!(key
        .verify_prehash(&vapid::digest(&other), &signature)
        .is_err());
}

#[test]
fn a_push_service_s_refusal_is_obeyed_for_as_long_as_it_says() {
    assert_eq!(retry_after_ms(Some("120"), 60), 120_000);
    assert_eq!(retry_after_ms(Some(" 7 "), 60), 7_000);
    assert_eq!(retry_after_ms(None, 60), 60_000);
    assert_eq!(
        retry_after_ms(Some("Wed, 21 Oct 2026 07:28:00 GMT"), 60),
        60_000
    );
    assert_eq!(retry_after_ms(Some("-5"), 60), 60_000);
    // A day at most.
    assert_eq!(retry_after_ms(Some("999999999"), 60), 86_400_000);
}

// ---- words -----------------------------------------------------------------

#[test]
fn words_are_cut_between_characters_and_a_path_stays_in_the_app() {
    assert_eq!(cut("abc", 2), "ab");
    assert_eq!(cut("\u{e9}\u{e9}\u{e9}", 2), "\u{e9}\u{e9}");
    assert_eq!(cut("ab", 80), "ab");
    for allowed in ["", "/", "/activity?id=7", "/a/b#c"] {
        assert!(path_allowed(allowed), "{allowed}");
    }
    let long = format!("/{}", "a".repeat(PATH_MAX));
    for refused in [
        "activity",
        "//evil.example",
        "https://evil.example",
        "/\\evil.example",
        "/a\nb",
        "/a\u{85}b",
        long.as_str(),
    ] {
        assert!(!path_allowed(refused), "{refused}");
    }
}

// ---- the limits ------------------------------------------------------------

#[test]
fn the_limits_are_the_design_s_numbers_and_each_is_set_by_its_name() {
    let mut limits = limits();
    let named = limits.named();
    assert_eq!(named.len(), 23);
    let design = [
        ("oneByOne", 3),
        ("countEveryS", 60),
        ("appHour", 20),
        ("appDay", 100),
        ("quietAfter", 10),
        ("deviceBurst", 10),
        ("deviceEveryS", 180),
        ("appShare", 4),
        ("serviceMinute", 600),
        ("nowHour", 5),
        ("nowDay", 20),
        ("nowDemotedS", 300),
        ("unseenDays", 14),
    ];
    for (name, number) in design {
        assert!(named.contains(&(name, number)), "{name}");
    }
    assert_eq!(limits.share(), 150);
    // Every name sets its own limit and no other.
    for (index, (name, _)) in named.iter().enumerate() {
        let before = limits.named();
        assert!(limits.set(name, 7), "{name}");
        let after = limits.named();
        for (other, (was, is)) in before.iter().zip(after.iter()).enumerate() {
            if other == index {
                assert_eq!(is.1, 7, "{name}");
            } else {
                assert_eq!(was, is, "{name} changed {}", was.0);
            }
        }
    }
    assert!(!limits.set("noSuchLimit", 1));
    // A pace, a share or a burst of nothing is not a limit.
    for name in [
        "appShare",
        "deviceEveryS",
        "deviceBurst",
        "serviceMinute",
        "tries",
        "pending",
        "devices",
        "apps",
        "askMs",
    ] {
        assert!(!limits.set(name, 0), "{name}");
    }
    assert!(!limits.set("pending", PENDING_MOST + 1));
    assert!(!limits.set("devices", DEVICES_MOST + 1));
    assert!(!limits.set("apps", APPS_MOST + 1));
    assert!(!limits.set("askS", 61));
    assert!(!limits.set("askMs", 5_001));
    assert!(!limits.set("askHourMs", 600_001));
    assert!(!limits.set("askAllHourMs", 3_600_001));
    assert!(limits.set("askAllHourMs", 0));
    assert!(limits.set("askHourMs", 0));
    assert!(limits.set("quietAfter", 0));
}

#[test]
fn a_notice_is_due_by_its_step_and_the_last_step_never_by_itself() {
    assert_eq!(due(1_000, 0), 1_000);
    assert_eq!(due(1_000, 60), 61_000);
    assert_eq!(due(1_000, 86_400), 86_401_000);
    assert_eq!(due(1_000, u32::MAX), u64::MAX);
}

#[test]
fn a_count_belongs_to_its_hour() {
    let mut window = Window::default();
    assert_eq!(window.count(5), 0);
    window.bump(5);
    window.bump(5);
    assert_eq!(window.count(5), 2);
    assert_eq!(window.count(6), 0);
    window.bump(6);
    assert_eq!(window.count(6), 1);
    assert_eq!(window.count(5), 0);
}

/// "10 wake-ups at once, then one every 3 minutes."
#[test]
fn a_device_is_woken_ten_times_at_once_and_then_once_in_three_minutes() {
    let limits = limits();
    let mut bucket = Bucket::full(0, &limits);
    for _ in 0..10 {
        bucket = bucket.at(1_000, &limits);
        assert!(bucket.tokens > 0);
        bucket.tokens -= 1;
    }
    assert_eq!(bucket.at(1_000, &limits).tokens, 0);
    // Nothing for three minutes from the first of the ten, then one.
    let empty = bucket.at(180_999, &limits);
    assert_eq!(empty.tokens, 0);
    assert_eq!(empty.next(&limits), 181_000);
    let one = bucket.at(181_000, &limits);
    assert_eq!(one.tokens, 1);
    // What is left of an interval is not lost.
    let later = bucket.at(181_000 + 359_999, &limits);
    assert_eq!(later.tokens, 2);
    assert_eq!(later.at, 361_000);
    assert_eq!(bucket.at(181_000 + 360_000, &limits).tokens, 3);
    // Never more than ten, however long nothing was sent.
    let rested = bucket.at(10 * DAY_MS, &limits);
    assert_eq!(rested.tokens, 10);
    assert_eq!(rested.at, 10 * DAY_MS);
}

#[test]
fn a_device_is_woken_when_the_first_of_its_notices_must_have_gone() {
    let limits = limits();
    // Nothing waits: nothing is done.
    assert_eq!(
        plan(0, &full(), false, &[], &[], &service(), &limits),
        Plan::Idle
    );
    // A notice that can wait a minute waits it,
    let minute = [waiting(WALLET, 60_000, false)];
    assert_eq!(
        plan(1_000, &full(), false, &minute, &[], &service(), &limits),
        Plan::Wait(60_000)
    );
    // and goes when the minute is up.
    assert_eq!(
        plan(60_000, &full(), false, &minute, &[], &service(), &limits),
        Plan::Wake {
            apps: vec![WALLET],
            urgent: false
        }
    );
    // Something sooner for the same device takes it along: one wake-up,
    // and only the app whose notice was due is charged.
    let both = [waiting(WALLET, 60_000, false), waiting(CHAT, 2_000, true)];
    assert_eq!(
        plan(2_000, &full(), false, &both, &[], &service(), &limits),
        Plan::Wake {
            apps: vec![CHAT],
            urgent: true
        }
    );
    // Two due notices of one app are one charge.
    let two = [waiting(WALLET, 1_000, false), waiting(WALLET, 1_500, false)];
    assert_eq!(
        plan(2_000, &full(), false, &two, &[], &service(), &limits),
        Plan::Wake {
            apps: vec![WALLET],
            urgent: false
        }
    );
}

#[test]
fn a_notice_that_never_goes_by_itself_wakes_nobody() {
    let limits = limits();
    let alone = [waiting(WALLET, u64::MAX, false)];
    assert_eq!(
        plan(DAY_MS, &full(), false, &alone, &[], &service(), &limits),
        Plan::Idle
    );
    // With something else it goes along, and is charged nothing.
    let along = [
        waiting(WALLET, u64::MAX, false),
        waiting(CHAT, 5_000, false),
    ];
    assert_eq!(
        plan(5_000, &full(), false, &along, &[], &service(), &limits),
        Plan::Wake {
            apps: vec![CHAT],
            urgent: false
        }
    );
}

#[test]
fn an_app_that_used_its_hour_wakes_nobody_until_it_is_opened() {
    let limits = limits();
    let held = [AppNow {
        held: true,
        ..app(WALLET)
    }];
    let notice = [waiting(WALLET, 0, false)];
    assert_eq!(
        plan(1_000, &full(), false, &notice, &held, &service(), &limits),
        Plan::Idle
    );
    // Not even with "now": an app has no urgency by claiming it.
    let urgent = [waiting(WALLET, 0, true)];
    assert_eq!(
        plan(1_000, &full(), false, &urgent, &held, &service(), &limits),
        Plan::Idle
    );
    // Another app's notice still wakes the device, and the held app's
    // notice goes along uncharged.
    let both = [waiting(WALLET, 0, false), waiting(CHAT, 0, false)];
    assert_eq!(
        plan(1_000, &full(), false, &both, &held, &service(), &limits),
        Plan::Wake {
            apps: vec![CHAT],
            urgent: false
        }
    );
}

#[test]
fn a_quiet_app_has_one_wake_up_a_day_and_its_now_still_goes() {
    let limits = limits();
    let notice = [waiting(WALLET, 0, false)];
    let quiet = [AppNow {
        quiet: true,
        ..app(WALLET)
    }];
    assert_eq!(
        plan(1_000, &full(), false, &notice, &quiet, &service(), &limits),
        Plan::Wake {
            apps: vec![WALLET],
            urgent: false
        }
    );
    let used = [AppNow {
        quiet: true,
        quiet_used: true,
        ..app(WALLET)
    }];
    assert_eq!(
        plan(1_000, &full(), false, &notice, &used, &service(), &limits),
        Plan::Idle
    );
    let urgent = [waiting(WALLET, 0, true)];
    assert_eq!(
        plan(1_000, &full(), false, &urgent, &used, &service(), &limits),
        Plan::Wake {
            apps: vec![WALLET],
            urgent: true
        }
    );
}

#[test]
fn a_device_not_seen_for_two_weeks_is_sent_only_now() {
    let limits = limits();
    let notice = [waiting(WALLET, 0, false)];
    assert_eq!(
        plan(1_000, &full(), true, &notice, &[], &service(), &limits),
        Plan::Idle
    );
    let both = [waiting(WALLET, 0, false), waiting(CHAT, 0, true)];
    assert_eq!(
        plan(1_000, &full(), true, &both, &[], &service(), &limits),
        Plan::Wake {
            apps: vec![CHAT],
            urgent: true
        }
    );
}

#[test]
fn an_empty_bucket_a_refusal_and_a_full_minute_each_make_the_device_wait() {
    let limits = limits();
    let notice = [waiting(WALLET, 0, false)];
    let empty = Bucket {
        tokens: 0,
        at: 5_000,
    };
    assert_eq!(
        plan(6_000, &empty, false, &notice, &[], &service(), &limits),
        Plan::Wait(185_000)
    );
    let refused = ServiceNow {
        refused_until: 90_000,
        ..service()
    };
    assert_eq!(
        plan(6_000, &full(), false, &notice, &[], &refused, &limits),
        Plan::Wait(90_000)
    );
    let busy = ServiceNow {
        used: 600,
        ..service()
    };
    assert_eq!(
        plan(6_000, &full(), false, &notice, &[], &busy, &limits),
        Plan::Wait(60_000)
    );
    let nearly = ServiceNow {
        used: 599,
        ..service()
    };
    assert_eq!(
        plan(6_000, &full(), false, &notice, &[], &nearly, &limits),
        Plan::Wake {
            apps: vec![WALLET],
            urgent: false
        }
    );
}

/// "One app, the whole node: a quarter of what the node may send in a
/// minute. Past it the app's notices wait their turn."
#[test]
fn an_app_that_used_its_quarter_of_the_minute_waits_for_the_next() {
    let limits = limits();
    let notice = [waiting(WALLET, 0, false)];
    let spent = [AppNow {
        share: 150,
        ..app(WALLET)
    }];
    assert_eq!(
        plan(6_000, &full(), false, &notice, &spent, &service(), &limits),
        Plan::Wait(60_000)
    );
    let nearly = [AppNow {
        share: 149,
        ..app(WALLET)
    }];
    assert_eq!(
        plan(6_000, &full(), false, &notice, &nearly, &service(), &limits),
        Plan::Wake {
            apps: vec![WALLET],
            urgent: false
        }
    );
    // It keeps nobody else waiting.
    let both = [waiting(WALLET, 0, false), waiting(CHAT, 0, false)];
    assert_eq!(
        plan(6_000, &full(), false, &both, &spent, &service(), &limits),
        Plan::Wake {
            apps: vec![CHAT],
            urgent: false
        }
    );
    // A notice of its own that is due after the minute waits for itself.
    let far = [waiting(WALLET, 300_000, false)];
    assert_eq!(
        plan(6_000, &full(), false, &far, &spent, &service(), &limits),
        Plan::Wait(300_000)
    );
}

// ---- the vault -------------------------------------------------------------

/// A vault that answers as the node's does, with a key of the test's.
struct Played {
    open: bool,
    epoch: u32,
    asked: Vec<(String, String, String)>,
}

impl vault::Vault for Played {
    fn ask(&mut self, request: &vault::Request) -> vault::Reply {
        self.asked.push((
            request.method.clone(),
            request.name.clone(),
            request.text.clone(),
        ));
        let mut reply = vault::Reply::default();
        if request.method == "unlocked" {
            reply.flag = self.open;
            return reply;
        }
        if !self.open {
            reply.error = Some("the vault is locked".into());
            return reply;
        }
        match request.method.as_str() {
            "epoch" => reply.text = self.epoch.to_string(),
            "spki" => {
                reply.bytes = vec![
                    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
                    0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
                ];
                reply.bytes.push(4);
                reply
                    .bytes
                    .extend_from_slice(&[request.text.parse::<u8>().unwrap(); 64]);
            }
            "sign" => reply.bytes = vec![1u8; 64],
            _ => reply.error = Some("no such method".into()),
        }
        reply
    }
}

#[test]
fn the_key_and_the_signature_are_asked_of_one_epoch_by_name() {
    let mut played = Played {
        open: true,
        epoch: 3,
        asked: Vec::new(),
    };
    assert!(vault::unlocked(&mut played));
    let (epoch, key) = vault::key(&mut played).unwrap();
    assert_eq!(epoch, 3);
    assert_eq!(key[0], 4);
    assert_eq!(key[1..], [3u8; 64]);
    assert_eq!(
        vault::sign(&mut played, epoch, &[0u8; 32]).unwrap().len(),
        64
    );
    assert_eq!(
        played.asked,
        [
            ("unlocked".to_string(), String::new(), String::new()),
            ("epoch".to_string(), "vapid".to_string(), String::new()),
            ("spki".to_string(), "vapid".to_string(), "3".to_string()),
            ("sign".to_string(), "vapid".to_string(), "3".to_string()),
        ]
    );
    let mut locked = Played {
        open: false,
        epoch: 3,
        asked: Vec::new(),
    };
    assert!(!vault::unlocked(&mut locked));
    assert_eq!(
        vault::key(&mut locked),
        Err("the vault is locked".to_string())
    );
    assert!(vault::sign(&mut locked, 3, &[0u8; 32]).is_err());
}

#[test]
fn a_server_has_an_hours_share_of_the_nodes_time_and_a_new_one_the_hour_after() {
    let mut limits = limits();
    assert!(limits.set("askHourMs", 10));
    // (A time as a clock has it: hours after nothing.)
    let t = 10 * HOUR_MS;
    let used = Used::default().at(t);
    assert_eq!(
        used,
        Used {
            hour: t,
            used_us: 0
        }
    );
    assert!(used.may_ask(limits.ask_hour_ms));
    // Just under the share: asked once more. At it: no more.
    let used = used.with(9_999);
    assert!(used.at(t + 1_000).may_ask(limits.ask_hour_ms));
    let used = used.with(1);
    assert!(!used.at(t + 1_000).may_ask(limits.ask_hour_ms));
    assert!(!used.at(t + HOUR_MS - 1).may_ask(limits.ask_hour_ms));
    // The hour after: nothing used.
    let after = used.at(t + HOUR_MS);
    assert_eq!(
        after,
        Used {
            hour: t + HOUR_MS,
            used_us: 0
        }
    );
    assert!(after.may_ask(limits.ask_hour_ms));
    // A clock that went back forgets nothing: the hour begins again where
    // the clock is now, with what was used in it; and it ends an hour
    // from there, so no server is left out until a time that was.
    let back = used.at(t - 1);
    assert_eq!(
        back,
        Used {
            hour: t - 1,
            used_us: used.used_us
        }
    );
    assert!(!back.may_ask(limits.ask_hour_ms));
    assert!(back.at(t - 1 + HOUR_MS).may_ask(limits.ask_hour_ms));
    // What was counted before it was used, and was not used, is given back.
    assert_eq!(used.without(4_000).used_us, used.used_us - 4_000);
    assert_eq!(used.without(u64::MAX).used_us, 0);
    // The same count of all apps together, against their share.
    assert!(!used.may_ask(10));
    assert!(used.may_ask(11));
    // No share: nobody is asked.
    assert!(limits.set("askHourMs", 0));
    assert!(!Used::default().at(t).may_ask(limits.ask_hour_ms));
    // Nothing overflows.
    let most = Used {
        hour: u64::MAX,
        used_us: u64::MAX,
    };
    assert_eq!(most.with(1).used_us, u64::MAX);
    assert_eq!(most.at(u64::MAX).hour, u64::MAX);
}

#[test]
fn an_address_is_one_however_it_was_written() {
    let normal = |url: &str| Endpoint::parse(url).unwrap().normal();
    let one = "https://fcm.googleapis.com/fcm/send/AbC";
    for same in [
        "https://fcm.googleapis.com/fcm/send/AbC",
        "https://FCM.GoogleAPIs.com/fcm/send/AbC",
        "https://fcm.googleapis.com:443/fcm/send/AbC",
    ] {
        assert_eq!(normal(same), one, "{same}");
    }
    // The path and the query are the push service's: case and every
    // character of them are part of the address.
    for other in [
        "https://fcm.googleapis.com/fcm/send/abc",
        "https://fcm.googleapis.com/fcm/send/AbC?x=1",
        "https://fcm.googleapis.com:8443/fcm/send/AbC",
        "http://fcm.googleapis.com/fcm/send/AbC",
    ] {
        assert_ne!(normal(other), one, "{other}");
    }
    assert_eq!(normal("https://push.example"), "https://push.example/");
    assert_eq!(normal("http://push.example:80/a"), "http://push.example/a");
    assert_eq!(
        normal("http://push.example:443/a"),
        "http://push.example:443/a"
    );
}

#[test]
fn a_door_knows_the_two_pages_it_is_for_and_no_other() {
    let root = "psibase.io";
    assert_eq!(caller(None, root), Caller::None);
    assert_eq!(
        caller(Some("https://supervisor.psibase.io"), root),
        Caller::Supervisor
    );
    assert_eq!(caller(Some("https://home.psibase.io"), root), Caller::Home);
    assert_eq!(
        caller(Some("https://home.psibase.io:8443"), root),
        Caller::Home
    );
    // An app's page, the network's own address, a page of another site, a
    // name that only ends like one of the two, and what is not an origin.
    for other in [
        "https://tokens.psibase.io",
        "https://psibase.io",
        "https://x-notify.psibase.io",
        "https://evil.example",
        "https://home.psibase.io.evil.example",
        "https://evilhome.psibase.io",
        "https://a.home.psibase.io",
        "https://supervisor.psibase.io.",
        "https://home.psibase.io/",
        "https://home.psibase.io:",
        "https://home.psibase.io:x",
        "http://home.psibase.io",
        "home.psibase.io",
        "null",
        "",
    ] {
        assert_eq!(caller(Some(other), root), Caller::Other, "{other}");
    }
    // A network on a localhost name may be plain http, as the node's own
    // rule for such names has it.
    assert_eq!(
        caller(Some("http://home.net1.localhost:8080"), "net1.localhost"),
        Caller::Home
    );
    assert_eq!(
        caller(Some("http://supervisor.localhost"), "localhost"),
        Caller::Supervisor
    );
    // No network's name: no page is one of its own.
    assert_eq!(caller(Some("https://home."), ""), Caller::Other);
}

#[test]
fn a_line_with_a_control_character_is_not_shown() {
    assert!(line_allowed("Paid 7"));
    assert!(line_allowed("é ü 你好"));
    for bad in [
        "a\nb",
        "a\tb",
        "a\u{1b}[31mb",
        "a\u{0}b",
        "a\u{7f}b",
        "a\u{85}b",
    ] {
        assert!(!line_allowed(bad), "{bad:?}");
    }
}
