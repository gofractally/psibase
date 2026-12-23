//! `x-notify`, the part that needs no node (`../../README.md` is the
//! contract with the dock).
//!
//! Here: a notice's id, which the dock computes too; the signed wake-up a
//! push service is sent (VAPID, RFC 8292), which has no content; what an
//! address of a push service may look like; and EVERY DECISION ABOUT WHEN
//! A DEVICE IS WOKEN ([`plan`]), as a function of what the service holds,
//! so that the limits are tested without a chain.
#![forbid(unsafe_code)]

use psio::{JsonText, PsszPack, PsszUnpack, Serde, ToPsszSchema};
use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// base64url without padding: how every byte string here is written.
pub mod b64 {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;

    pub fn encode(bytes: &[u8]) -> String {
        URL_SAFE_NO_PAD.encode(bytes)
    }
    pub fn decode(text: &str) -> Option<Vec<u8>> {
        URL_SAFE_NO_PAD.decode(text).ok()
    }
}

// ---- sizes -----------------------------------------------------------------

/// A device's name, in characters.
pub const NAME_MAX: usize = 40;
/// A notice's title, and its text, in characters.
pub const LINE_MAX: usize = 80;
/// A notice's path, in bytes.
pub const PATH_MAX: usize = 256;
/// A push address, in bytes.
pub const ENDPOINT_MAX: usize = 2048;
/// A device's secret, in bytes.
pub const SECRET_LEN: usize = 32;
/// Ids in one "I have it".
pub const HAVE_MAX: usize = 64;

/// At most `max` characters of `line`, cut between two characters.
pub fn cut(line: &str, max: usize) -> String {
    line.chars().take(max).collect()
}

/// Whether a press may open `path` against the app's address: the rule
/// the badge form has (`psibase_client_plugin::badge::path_allowed`).
/// `https://x`, `//x` and `/\x` would each take the press out of the app.
pub fn path_allowed(path: &str) -> bool {
    if path.is_empty() {
        return true;
    }
    let mut characters = path.chars();
    path.len() <= PATH_MAX
        && characters.next() == Some('/')
        && characters.next() != Some('/')
        && !path
            .chars()
            .any(|c| c == '\\' || matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}'))
}

// ---- a notice's id ---------------------------------------------------------

/// What a notice's id is made of. `service` is the account's number,
/// `type` the event's type exactly as a socket carries it (the kind bit
/// and the mark with it), `data` the event's data.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText, Serde,
)]
pub struct NoticeKey {
    pub block: u32,
    pub service: u64,
    pub r#type: u64,
    pub data: Vec<u8>,
}

/// The first 16 bytes of the SHA-256 of the packed [`NoticeKey`].
pub fn notice_id(key: &NoticeKey) -> [u8; 16] {
    let mut id = [0u8; 16];
    id.copy_from_slice(&sha256(&psio::to_pssz(key))[..16]);
    id
}

/// A notice's id as the dock and the service write it.
pub fn id_text(id: &[u8; 16]) -> String {
    b64::encode(id)
}

pub fn id_of_text(text: &str) -> Option<[u8; 16]> {
    // (22 characters and nothing else: one spelling for one id.)
    if text.len() != 22 {
        return None;
    }
    let bytes = b64::decode(text)?;
    let id: [u8; 16] = bytes.try_into().ok()?;
    (id_text(&id) == text).then_some(id)
}

/// The id of an app's one counting notice: not an id of an event.
pub fn count_id(app: &str) -> String {
    format!("count.{app}")
}

// ---- a device --------------------------------------------------------------

/// A device's id as it is written: 16 hex digits.
pub fn device_text(id: u64) -> String {
    format!("{id:016x}")
}

pub fn device_of_text(text: &str) -> Option<u64> {
    if text.len() != 16
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    u64::from_str_radix(text, 16).ok()
}

/// A device's secret as it was sent: base64url of [`SECRET_LEN`] bytes.
pub fn secret_of_text(text: &str) -> Option<[u8; SECRET_LEN]> {
    b64::decode(text)?.try_into().ok()
}

/// `<device id>.<secret>`: what a device proves itself with.
pub fn device_proof(text: &str) -> Option<(u64, [u8; SECRET_LEN])> {
    let (id, secret) = text.split_once('.')?;
    Some((device_of_text(id)?, secret_of_text(secret)?))
}

/// The proof of `Authorization: Device <id>.<secret>`.
pub fn device_authorization(header: &str) -> Option<(u64, [u8; SECRET_LEN])> {
    device_proof(header.strip_prefix("Device ")?.trim())
}

// ---- the page that asks ----------------------------------------------------

/// WHOSE PAGE A REQUEST IS FROM, by the `Origin` a browser puts on it (a
/// page cannot set or drop it). The doors are for two pages of the
/// network and for no other: the host page (`supervisor.<network>`),
/// where a person's session lives, and Home (`home.<network>`), whose
/// page and worker hold a device's secret. AN APP'S PAGE IS CODE NOBODY
/// VOUCHED FOR: it is [`Caller::Other`], like a page of another site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// No `Origin`: not a page of another origin. (A browser puts one on
    /// every request a page makes across origins that carries a header
    /// of the page's own, as these doors require.)
    None,
    Supervisor,
    Home,
    Other,
}

/// The account whose page holds a person's session, and Home's.
pub const SUPERVISOR: &str = "supervisor";
pub const HOME: &str = "home";

/// `origin` is a request's `Origin` if it has one; `root` the network's
/// address as the node's operator gave it, without a port. An origin is
/// one of the two only as `https://<name>.<root>`, with any port (the
/// scheme may be `http` where the network is a `localhost`, as the
/// node's own rule for such names has it).
pub fn caller(origin: Option<&str>, root: &str) -> Caller {
    let Some(origin) = origin else {
        return Caller::None;
    };
    let (secure, rest) = match origin.strip_prefix("https://") {
        Some(rest) => (true, rest),
        None => match origin.strip_prefix("http://") {
            Some(rest) => (false, rest),
            None => return Caller::Other,
        },
    };
    let host = match rest.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => rest,
    };
    let local = root == "localhost" || root.ends_with(".localhost");
    if root.is_empty() || !(secure || local) {
        return Caller::Other;
    }
    match host
        .strip_suffix(root)
        .and_then(|name| name.strip_suffix('.'))
    {
        Some(SUPERVISOR) => Caller::Supervisor,
        Some(HOME) => Caller::Home,
        _ => Caller::Other,
    }
}

/// Whether a line an app wrote may be shown as it is: no control
/// character in it (a line break, a tab, an escape). (Characters that are
/// written as nothing or turn the text around them are the shared
/// plain-text rule's to refuse, where a line is shown.)
pub fn line_allowed(line: &str) -> bool {
    !line.chars().any(char::is_control)
}

// ---- a push address --------------------------------------------------------

/// The push services a node knows unless its operator says otherwise:
/// Google's, Mozilla's, Apple's, Microsoft's. A host is a service's when
/// it is that name or ends in a dot and that name.
pub const SERVICES: [&str; 4] = [
    "fcm.googleapis.com",
    "push.services.mozilla.com",
    "push.apple.com",
    "notify.windows.com",
];

/// A push address, taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub secure: bool,
    /// Lower case.
    pub host: String,
    pub port: Option<u16>,
    /// The path and the query, from the first `/`.
    pub target: String,
}

impl Endpoint {
    /// None for anything that is not plainly `http(s)://host[:port]/...`:
    /// a name and a password, a host in brackets, a fragment, a space or a
    /// control character, an address over [`ENDPOINT_MAX`].
    pub fn parse(url: &str) -> Option<Endpoint> {
        if url.len() > ENDPOINT_MAX {
            return None;
        }
        let (secure, rest) = match url.strip_prefix("https://") {
            Some(rest) => (true, rest),
            None => (false, url.strip_prefix("http://")?),
        };
        let cut = rest.find('/').unwrap_or(rest.len());
        let (authority, target) = rest.split_at(cut);
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => {
                if port.is_empty() || port.len() > 5 || !port.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                (host, Some(port.parse::<u16>().ok()?))
            }
            None => (authority, None),
        };
        let host = host.to_ascii_lowercase();
        let label_ok = |label: &str| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        if host.len() > 253 || !host.split('.').all(label_ok) {
            return None;
        }
        if target
            .chars()
            .any(|c| c == '#' || c == '\\' || c == ' ' || c.is_control() || !c.is_ascii())
        {
            return None;
        }
        Some(Endpoint {
            secure,
            host,
            port,
            target: if target.is_empty() {
                "/".into()
            } else {
                target.into()
            },
        })
    }

    /// THE ADDRESS AS ONE STRING WHATEVER WAY IT WAS WRITTEN: the scheme
    /// and the host in lower case, no port where it is the scheme's own
    /// (443, 80), and the path and query as they are (they are the push
    /// service's, and case matters in them). What "one address, one
    /// account" is keyed on. (A push service that ignores part of a query
    /// has several addresses for one subscription that this cannot know
    /// to be one: Microsoft's carries the subscription IN the query.)
    pub fn normal(&self) -> String {
        let own = if self.secure { 443 } else { 80 };
        let port = match self.port {
            Some(port) if port != own => format!(":{port}"),
            _ => String::new(),
        };
        format!(
            "{}://{}{port}{}",
            if self.secure { "https" } else { "http" },
            self.host,
            self.target
        )
    }

    /// The host with its port, if it has one: a request's `Host`.
    pub fn authority(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }

    /// The push service's origin: what the signed wake-up is made out to
    /// (RFC 8292, the `aud` claim).
    pub fn audience(&self) -> String {
        format!(
            "{}://{}",
            if self.secure { "https" } else { "http" },
            self.authority()
        )
    }
}

/// The one of `services` that `host` is of: the longest, if it is of
/// several. A PUSH SERVICE IS ONE, WHATEVER HOST OF IT AN ADDRESS NAMES:
/// what a node counts for it, and what it is told by it, is kept under
/// this name and not under the address's host.
pub fn service_of(host: &str, services: &[String]) -> Option<String> {
    services
        .iter()
        .map(|service| service.to_ascii_lowercase())
        .filter(|service| {
            !service.is_empty()
                && (host == service
                    || host
                        .strip_suffix(service.as_str())
                        .is_some_and(|before| before.ends_with('.')))
        })
        .max_by_key(|service| service.len())
}

/// Whether `host` is of one of `services`.
pub fn known(host: &str, services: &[String]) -> bool {
    service_of(host, services).is_some()
}

/// Whom a push service may write to about this node (RFC 8292, the `sub`
/// claim): a `mailto:` or an `https:` address, plain printable ASCII.
pub fn contact_allowed(contact: &str) -> bool {
    (contact.starts_with("mailto:") || contact.starts_with("https://"))
        && contact.len() <= 256
        && contact
            .bytes()
            .all(|b| (0x21..0x7f).contains(&b) && b != b'"' && b != b'\\')
}

// ---- the signed wake-up (VAPID) --------------------------------------------

pub mod vapid {
    use super::{b64, sha256};

    /// How long a signed wake-up is good for, seconds (a push service
    /// accepts a day at most).
    pub const LIFE_S: u64 = 12 * 3600;

    const HEADER: &str = r#"{"typ":"JWT","alg":"ES256"}"#;

    /// The beginning of every P-256 public key in DER; the uncompressed
    /// point follows.
    const SPKI_HEAD: [u8; 26] = [
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];

    /// The 65 bytes of a P-256 public key given as the node's vault gives
    /// it (DER): what a browser takes as `applicationServerKey`.
    pub fn point_of_spki(der: &[u8]) -> Option<[u8; 65]> {
        let point: [u8; 65] = der.strip_prefix(&SPKI_HEAD)?.try_into().ok()?;
        (point[0] == 4).then_some(point)
    }

    /// What is signed: the token's first two parts. `audience` and
    /// `contact` are written as they are, so neither may hold a `"` or a
    /// `\` ([`super::Endpoint::audience`], [`super::contact_allowed`]).
    pub fn signing_input(audience: &str, expires_s: u64, contact: &str) -> String {
        let claims = format!(r#"{{"aud":"{audience}","exp":{expires_s},"sub":"{contact}"}}"#);
        format!(
            "{}.{}",
            b64::encode(HEADER.as_bytes()),
            b64::encode(claims.as_bytes())
        )
    }

    /// What the node's key signs (ES256: ECDSA over the SHA-256).
    pub fn digest(signing_input: &str) -> [u8; 32] {
        sha256(signing_input.as_bytes())
    }

    /// The request's `Authorization`: the token and the key it verifies
    /// under. `signature` is r and s, 64 bytes.
    pub fn authorization(signing_input: &str, signature: &[u8], key: &[u8; 65]) -> String {
        format!(
            "vapid t={signing_input}.{}, k={}",
            b64::encode(signature),
            b64::encode(key)
        )
    }
}

/// How long a push service asked to be left alone (`Retry-After` in
/// seconds), in milliseconds: `default_s` when it did not say or said a
/// date, a day at most.
pub fn retry_after_ms(value: Option<&str>, default_s: u64) -> u64 {
    let seconds = value
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(default_s);
    seconds.min(86_400) * 1000
}

// ---- the limits ------------------------------------------------------------

/// Every limit x-notify keeps: each a setting of the node's operator.
/// The numbers of [`Limits::default`] are the design's.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText, Serde)]
pub struct Limits {
    /// Notices of one app a device shows one by one; after that the app
    /// has one notice that counts, until the person opens the app.
    pub one_by_one: u32,
    /// The least time between two changes of that counting notice, seconds.
    pub count_every_s: u32,
    /// Wake-ups for one account and app in an hour, and in a day. Past
    /// either nothing more is sent for the app until the person opens it.
    pub app_hour: u32,
    pub app_day: u32,
    /// The person opened none of the app's last this many: the app goes
    /// quiet for the account (one wake-up a day, but for "now").
    pub quiet_after: u32,
    /// A device is woken this many times at once, then once every
    /// `device_every_s` seconds.
    pub device_burst: u32,
    pub device_every_s: u32,
    /// One app has at most one part in this many of a push service's
    /// minute.
    pub app_share: u32,
    /// Requests to one push service in a minute.
    pub service_minute: u32,
    /// "Now" for one account and app in an hour, and in a day. Past
    /// either the app's "now" waits `now_demoted_s` seconds as the rest.
    pub now_hour: u32,
    pub now_day: u32,
    pub now_demoted_s: u32,
    /// A device not seen for this many days is sent only "now".
    pub unseen_days: u32,
    /// Devices one account may have.
    pub devices: u32,
    /// Apps one device may have on or muted.
    pub apps: u32,
    /// Notices kept for one device.
    pub pending: u32,
    /// A block older than this is told to nobody, seconds.
    pub stale_s: u32,
    /// How long a push service is asked to hold a wake-up, seconds.
    pub hold_s: u32,
    /// Wake-ups that failed in a row before a device is given up.
    pub tries: u32,
    /// How long a notice waits for its app to say how it reads before it
    /// is told without the app's words, seconds.
    pub ask_s: u32,
    /// The node's time one app's server has, in one call that asks, to
    /// say how its events read, milliseconds. Past it the call is ended.
    pub ask_ms: u32,
    /// The node's time one app has in an hour for the same, whatever
    /// server answers for it, milliseconds: once it is used the app's
    /// server is not asked until the hour is over. 0: no app's server is
    /// asked, ever.
    pub ask_hour_ms: u32,
    /// The node's time all apps together have in an hour for the same,
    /// milliseconds: once it is used no app's server is asked until the
    /// hour is over. (Apps are cheap to make: without this, enough of
    /// them have all of the node's time.)
    pub ask_all_hour_ms: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            one_by_one: 3,
            count_every_s: 60,
            app_hour: 20,
            app_day: 100,
            quiet_after: 10,
            device_burst: 10,
            device_every_s: 180,
            app_share: 4,
            service_minute: 600,
            now_hour: 5,
            now_day: 20,
            now_demoted_s: 300,
            unseen_days: 14,
            devices: 8,
            apps: 64,
            pending: 64,
            stale_s: 3600,
            hold_s: 86_400,
            tries: 5,
            ask_s: 3,
            ask_ms: 250,
            ask_hour_ms: 10_000,
            ask_all_hour_ms: 60_000,
        }
    }
}

impl Limits {
    /// Each limit by its name, in the order of the fields.
    pub fn named(&self) -> [(&'static str, u32); 23] {
        [
            ("oneByOne", self.one_by_one),
            ("countEveryS", self.count_every_s),
            ("appHour", self.app_hour),
            ("appDay", self.app_day),
            ("quietAfter", self.quiet_after),
            ("deviceBurst", self.device_burst),
            ("deviceEveryS", self.device_every_s),
            ("appShare", self.app_share),
            ("serviceMinute", self.service_minute),
            ("nowHour", self.now_hour),
            ("nowDay", self.now_day),
            ("nowDemotedS", self.now_demoted_s),
            ("unseenDays", self.unseen_days),
            ("devices", self.devices),
            ("apps", self.apps),
            ("pending", self.pending),
            ("staleS", self.stale_s),
            ("holdS", self.hold_s),
            ("tries", self.tries),
            ("askS", self.ask_s),
            ("askMs", self.ask_ms),
            ("askHourMs", self.ask_hour_ms),
            ("askAllHourMs", self.ask_all_hour_ms),
        ]
    }

    /// Sets the limit of that name. False: no limit has it, or the value
    /// is one a limit cannot have (a share or a pace of nothing; more
    /// kept than [`PENDING_MOST`], [`DEVICES_MOST`] or [`APPS_MOST`]).
    pub fn set(&mut self, name: &str, value: u32) -> bool {
        let field = match name {
            "oneByOne" => &mut self.one_by_one,
            "countEveryS" => &mut self.count_every_s,
            "appHour" => &mut self.app_hour,
            "appDay" => &mut self.app_day,
            "quietAfter" => &mut self.quiet_after,
            "deviceBurst" => &mut self.device_burst,
            "deviceEveryS" => &mut self.device_every_s,
            "appShare" => &mut self.app_share,
            "serviceMinute" => &mut self.service_minute,
            "nowHour" => &mut self.now_hour,
            "nowDay" => &mut self.now_day,
            "nowDemotedS" => &mut self.now_demoted_s,
            "unseenDays" => &mut self.unseen_days,
            "devices" => &mut self.devices,
            "apps" => &mut self.apps,
            "pending" => &mut self.pending,
            "staleS" => &mut self.stale_s,
            "holdS" => &mut self.hold_s,
            "tries" => &mut self.tries,
            "askS" => &mut self.ask_s,
            "askMs" => &mut self.ask_ms,
            "askHourMs" => &mut self.ask_hour_ms,
            "askAllHourMs" => &mut self.ask_all_hour_ms,
            _ => return false,
        };
        let allowed = match name {
            "appShare" | "deviceEveryS" | "deviceBurst" | "serviceMinute" | "tries" => value >= 1,
            "pending" => (1..=PENDING_MOST).contains(&value),
            "devices" => (1..=DEVICES_MOST).contains(&value),
            "apps" => (1..=APPS_MOST).contains(&value),
            "holdS" => value <= 86_400 * 28,
            "askS" => value <= 60,
            "askMs" => (1..=5_000).contains(&value),
            "askHourMs" => value <= 600_000,
            "askAllHourMs" => value <= 3_600_000,
            _ => true,
        };
        if allowed {
            *field = value;
        }
        allowed
    }

    /// What one app may have of a push service's minute.
    pub fn share(&self) -> u32 {
        (self.service_minute / self.app_share.max(1)).max(1)
    }
}

/// The most an operator can let one device keep, one account have, and
/// one device have apps.
pub const PENDING_MOST: u32 = 256;
pub const DEVICES_MOST: u32 = 64;
pub const APPS_MOST: u32 = 256;
/// An event's data that is kept for its app to say how it reads, bytes.
/// An event with more is told as any other, and names its app only.
pub const DATA_MAX: usize = 4096;

pub const MINUTE_MS: u64 = 60_000;
pub const HOUR_MS: u64 = 3_600_000;

/// WHAT AN APP HAS USED OF THE NODE'S TIME (or all apps together), its
/// server saying how its events read, in the hour that began at `hour`
/// (milliseconds; `used_us` in microseconds).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Used {
    pub hour: u64,
    pub used_us: u64,
}

impl Used {
    /// The account as of `now`: an hour that is over is followed by one
    /// that begins now, with nothing used. A CLOCK THAT WENT BACK FORGETS
    /// NOTHING: the hour begins again at `now`, with what was used in it.
    pub fn at(self, now: u64) -> Used {
        if now >= self.hour.saturating_add(HOUR_MS) {
            Used {
                hour: now,
                used_us: 0,
            }
        } else if now < self.hour {
            Used {
                hour: now,
                used_us: self.used_us,
            }
        } else {
            self
        }
    }

    /// With `less_us` given back: what was counted before it was used and
    /// was not used after all.
    pub fn without(self, less_us: u64) -> Used {
        Used {
            hour: self.hour,
            used_us: self.used_us.saturating_sub(less_us),
        }
    }

    /// With `more_us` used.
    pub fn with(self, more_us: u64) -> Used {
        Used {
            hour: self.hour,
            used_us: self.used_us.saturating_add(more_us),
        }
    }

    /// Whether there is still asking in this hour: less than the hour's
    /// share (milliseconds) is used. (What an asking may take is counted
    /// before it is asked, so no more than the share and one asking's is
    /// ever used in an hour.)
    pub fn may_ask(self, share_ms: u32) -> bool {
        self.used_us < u64::from(share_ms) * 1000
    }
}
pub const DAY_MS: u64 = 86_400_000;

/// When a notice must have gone by: `seconds` is the mark's step
/// (`psibase::UI_EVENT_SOON_SECONDS`); the step that never goes by itself
/// has no time.
pub fn due(now: u64, seconds: u32) -> u64 {
    match seconds {
        u32::MAX => u64::MAX,
        seconds => now.saturating_add(u64::from(seconds) * 1000),
    }
}

/// A count within one hour, one day or one minute: `index` says which.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText, Serde,
)]
pub struct Window {
    pub index: u64,
    pub n: u32,
}

impl Window {
    /// The count in the window `index`: nothing if this is another's.
    pub fn count(&self, index: u64) -> u32 {
        if self.index == index {
            self.n
        } else {
            0
        }
    }
    /// One more in the window `index`.
    pub fn bump(&mut self, index: u64) {
        *self = Window {
            index,
            n: self.count(index).saturating_add(1),
        };
    }
}

/// How many wake-ups a device may still be sent at once.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText, Serde,
)]
pub struct Bucket {
    pub tokens: u32,
    /// When `tokens` was counted, milliseconds.
    pub at: u64,
}

impl Bucket {
    pub fn full(now: u64, limits: &Limits) -> Bucket {
        Bucket {
            tokens: limits.device_burst,
            at: now,
        }
    }

    /// The bucket as it is at `now`: one more for every
    /// `device_every_s` that passed, `device_burst` at most.
    pub fn at(&self, now: u64, limits: &Limits) -> Bucket {
        let every = u64::from(limits.device_every_s.max(1)) * 1000;
        let gained = now.saturating_sub(self.at) / every;
        let tokens = u64::from(self.tokens).saturating_add(gained);
        if tokens >= u64::from(limits.device_burst) {
            Bucket::full(now, limits)
        } else {
            Bucket {
                tokens: tokens as u32,
                at: self.at + gained * every,
            }
        }
    }

    /// When an empty bucket has one again.
    pub fn next(&self, limits: &Limits) -> u64 {
        self.at + u64::from(limits.device_every_s.max(1)) * 1000
    }
}

/// A notice a device has not been woken for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waiting {
    pub app: u64,
    /// When it must have gone by; `u64::MAX`: never by itself.
    pub due: u64,
    /// Marked "now", and the app still had a "now" to claim.
    pub now: bool,
}

/// What x-notify holds about one app for the device's account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppNow {
    pub app: u64,
    /// The account's hour or day of this app is used up: nothing more
    /// until the person opens it.
    pub held: bool,
    /// The person opened none of its last notices.
    pub quiet: bool,
    /// The quiet app's one wake-up of today is used.
    pub quiet_used: bool,
    /// What the app has used of the push service's minute.
    pub share: u32,
}

/// What the node holds about the device's push service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceNow {
    /// Requests sent to it this minute.
    pub used: u32,
    /// The service asked to be left alone until then.
    pub refused_until: u64,
    /// When this minute ends.
    pub minute_end: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Nothing the device has is a reason to wake it.
    Idle,
    /// Look again then.
    Wait(u64),
    /// Wake it now. Everything it has goes along; `apps` are those whose
    /// notices were the reason (each is charged one wake-up), `urgent`
    /// that one of them was "now".
    Wake { apps: Vec<u64>, urgent: bool },
}

/// WHETHER A DEVICE IS WOKEN NOW. `bucket` is the device's as it is at
/// `now` ([`Bucket::at`]); `unseen`, that the device was not seen for
/// `unseen_days`; `apps` has a line for each app in `waiting` (an app
/// without one is taken as in good standing).
///
/// A notice is a reason to wake the device unless its app is held, or
/// quiet with today's one used and the notice not "now", or the device is
/// unseen and the notice not "now". An app that has used its share of the
/// minute is a reason again when the minute ends. The device is woken at
/// the earliest time one of its reasons must have gone by, and not while
/// its bucket is empty, its push service asked to be left alone, or the
/// service's minute is used up.
pub fn plan(
    now: u64,
    bucket: &Bucket,
    unseen: bool,
    waiting: &[Waiting],
    apps: &[AppNow],
    service: &ServiceNow,
    limits: &Limits,
) -> Plan {
    let good = |app: u64| AppNow {
        app,
        held: false,
        quiet: false,
        quiet_used: false,
        share: 0,
    };
    let state = |app: u64| {
        apps.iter()
            .find(|state| state.app == app)
            .copied()
            .unwrap_or_else(|| good(app))
    };
    // The earliest a reason is due; the earliest something that is no
    // reason yet becomes one.
    let mut earliest = u64::MAX;
    let mut later = u64::MAX;
    let mut reasons: Vec<&Waiting> = Vec::new();
    for notice in waiting {
        let app = state(notice.app);
        if (unseen && !notice.now) || app.held || (app.quiet && app.quiet_used && !notice.now) {
            continue;
        }
        if notice.due == u64::MAX {
            continue;
        }
        if app.share >= limits.share() {
            later = later.min(notice.due.max(service.minute_end));
            continue;
        }
        earliest = earliest.min(notice.due);
        reasons.push(notice);
    }
    if earliest > now {
        return match earliest.min(later) {
            u64::MAX => Plan::Idle,
            then => Plan::Wait(then),
        };
    }
    if bucket.tokens == 0 {
        return Plan::Wait(bucket.next(limits));
    }
    if service.refused_until > now {
        return Plan::Wait(service.refused_until);
    }
    if service.used >= limits.service_minute {
        return Plan::Wait(service.minute_end);
    }
    let mut charged: Vec<u64> = Vec::new();
    let mut urgent = false;
    for notice in reasons.into_iter().filter(|notice| notice.due <= now) {
        if !charged.contains(&notice.app) {
            charged.push(notice.app);
        }
        urgent |= notice.now;
    }
    Plan::Wake {
        apps: charged,
        urgent,
    }
}

// ---- the node's vault, as x-notify asks it ---------------------------------

/// The request and the reply of the node's vault, field for field
/// (`rust/psibase_vault`), and the three questions x-notify has: is it
/// open, what is the key, sign this. The key is the vault's
/// `x-notify.vapid`: the node puts the asking service's name before the
/// label, and makes the key the first time it is asked for.
pub mod vault {
    use psio::{PsszPack, PsszUnpack};

    /// The key every wake-up of this node is signed with.
    pub const VAPID: &str = "vapid";

    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
    pub struct Request {
        pub method: String,
        pub name: String,
        pub passphrase: String,
        pub text: String,
        pub bytes: Vec<u8>,
        pub file: Vec<u8>,
        pub entropy: Vec<u8>,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
    pub struct Reply {
        /// Why not, if it was not done.
        pub error: Option<String>,
        pub text: String,
        pub bytes: Vec<u8>,
        pub file: Vec<u8>,
        pub flag: bool,
    }

    /// What carries a request to the node's vault and brings its reply.
    pub trait Vault {
        fn ask(&mut self, request: &Request) -> Reply;
    }

    const NOT_AN_ANSWER: &str = "the node's vault answered what is not an answer";

    fn asked(
        vault: &mut dyn Vault,
        method: &str,
        name: &str,
        text: String,
        bytes: &[u8],
    ) -> Result<Reply, String> {
        let reply = vault.ask(&Request {
            method: method.to_string(),
            name: name.to_string(),
            text,
            bytes: bytes.to_vec(),
            ..Request::default()
        });
        match reply.error {
            Some(why) => Err(why),
            None => Ok(reply),
        }
    }

    /// Whether the vault is open now. A node with no vault: false.
    pub fn unlocked(vault: &mut dyn Vault) -> bool {
        asked(vault, "unlocked", "", String::new(), &[]).is_ok_and(|reply| reply.flag)
    }

    /// The key that signs now: its epoch, and its 65 bytes. THE EPOCH IS
    /// ASKED FIRST AND THE KEY IS THAT EPOCH'S BY NAME, and a signature is
    /// asked of that epoch too: what is signed verifies under the key
    /// that was read, or nothing is signed.
    pub fn key(vault: &mut dyn Vault) -> Result<(u32, [u8; 65]), String> {
        let reply = asked(vault, "epoch", VAPID, String::new(), &[])?;
        let epoch: u32 = reply.text.parse().map_err(|_| NOT_AN_ANSWER.to_string())?;
        let reply = asked(vault, "spki", VAPID, epoch.to_string(), &[])?;
        let point =
            super::vapid::point_of_spki(&reply.bytes).ok_or_else(|| NOT_AN_ANSWER.to_string())?;
        Ok((epoch, point))
    }

    /// The signature (r and s, 64 bytes) of `digest` by the key of `epoch`.
    pub fn sign(vault: &mut dyn Vault, epoch: u32, digest: &[u8; 32]) -> Result<Vec<u8>, String> {
        let reply = asked(vault, "sign", VAPID, epoch.to_string(), digest)?;
        (reply.bytes.len() == 64)
            .then_some(reply.bytes)
            .ok_or_else(|| NOT_AN_ANSWER.to_string())
    }
}
