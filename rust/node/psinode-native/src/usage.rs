//! Usage metering: identities, counters and the retention rule (C++
//! `psibase/usage.hpp`, `common/src/usage.cpp`, and the part of
//! `HttpHeaders.cpp` that reads `Forwarded` / `X-Forwarded-For`).
//!
//! Nothing here is consensus: identities and counters exist in the node's
//! memory and in its own (subjective) storage only. The row types
//! (`UsageRow`, `UsageCounters`, `UsageConfigRow`) are `psibase`'s.

use psibase::{AccountNumber, IPAddress, IPV4Address, IPV6Address, SocketEndpoint, UsageCounters};

/// What kind of party an identity is. The value is part of the stored key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum UsageKind {
    /// The node itself and its operator's own connections: `local:unix`,
    /// `local:loopback`, `local:node`, `local:unknown`.
    Local = 0,
    /// An unauthenticated client, by address: an IPv4 address, or the /64
    /// prefix of an IPv6 address.
    Ip = 1,
    /// A request that carried a valid login token: the account it names.
    Account = 2,
    /// A peer (p2p) connection, by the address of that connection.
    Peer = 3,
    /// Reserved. Not produced.
    Guest = 4,
    /// An app's host: what callers with no session used of it
    /// (gofractally/psibase#2328). Such a request is counted twice, here
    /// and under the caller's address.
    Host = 5,
    /// A browser that is not signed in, by the id the node gave it.
    Visitor = 6,
    /// Aggregates, one per kind above; the id is that kind's name.
    Expired = 254,
    Overflow = 255,
}

pub const MAX_USAGE_ID_LENGTH: usize = 64;

const BASE_KINDS: [UsageKind; 7] = [
    UsageKind::Local,
    UsageKind::Ip,
    UsageKind::Account,
    UsageKind::Peer,
    UsageKind::Guest,
    UsageKind::Host,
    UsageKind::Visitor,
];

impl UsageKind {
    pub fn name(self) -> &'static str {
        match self {
            UsageKind::Local => "local",
            UsageKind::Ip => "ip",
            UsageKind::Account => "account",
            UsageKind::Peer => "peer",
            UsageKind::Guest => "guest",
            UsageKind::Host => "host",
            UsageKind::Visitor => "visitor",
            UsageKind::Expired => "expired",
            UsageKind::Overflow => "overflow",
        }
    }
    /// C++ `parseUsageKind`.
    pub fn parse(text: &str) -> Option<UsageKind> {
        BASE_KINDS
            .into_iter()
            .chain([UsageKind::Expired, UsageKind::Overflow])
            .find(|kind| kind.name() == text)
    }
    /// The kind a stored `UsageRow::kind` is, if it is one.
    pub fn from_u8(value: u8) -> Option<UsageKind> {
        BASE_KINDS
            .into_iter()
            .chain([UsageKind::Expired, UsageKind::Overflow])
            .find(|kind| *kind as u8 == value)
    }
    /// True for the kinds that hold aggregates instead of one party.
    pub fn is_aggregate(self) -> bool {
        matches!(self, UsageKind::Expired | UsageKind::Overflow)
    }
}

const LOCAL_IDS: [&str; 4] = ["unix", "loopback", "node", "unknown"];

fn is_local_id(id: &str) -> bool {
    LOCAL_IDS.contains(&id)
}

/// IPv4-mapped IPv6 (`::ffff:a.b.c.d`) is the IPv4 address.
fn mapped_v4(addr: &IPV6Address) -> Option<IPV4Address> {
    let b = &addr.bytes;
    if b[..10].iter().any(|x| *x != 0) || b[10] != 0xff || b[11] != 0xff {
        return None;
    }
    Some(IPV4Address {
        bytes: [b[12], b[13], b[14], b[15]],
    })
}

fn address_id(addr: &IPAddress) -> String {
    match addr {
        IPAddress::IPV4Address(_) => addr.to_string(),
        IPAddress::IPV6Address(v6) => {
            if let Some(v4) = mapped_v4(v6) {
                return IPAddress::IPV4Address(v4).to_string();
            }
            let mut prefix = IPV6Address {
                bytes: v6.bytes,
                zone: 0,
            };
            prefix.bytes[8..].fill(0);
            format!("{}/64", IPAddress::IPV6Address(prefix))
        }
    }
}

/// An address id is valid if it is what `address_id` produces.
fn is_address_id(id: &str) -> bool {
    if let Ok(addr @ IPAddress::IPV4Address(_)) = id.parse::<IPAddress>() {
        return address_id(&addr) == id;
    }
    let Some(text) = id.strip_suffix("/64") else {
        return false;
    };
    match text.parse::<IPAddress>() {
        Ok(ref addr @ IPAddress::IPV6Address(ref v6)) => {
            mapped_v4(v6).is_none() && address_id(addr) == id
        }
        _ => false,
    }
}

fn address_of(endpoint: &SocketEndpoint) -> Option<IPAddress> {
    match endpoint {
        SocketEndpoint::IPV4Endpoint(v4) => Some(IPAddress::IPV4Address(v4.address.clone())),
        SocketEndpoint::IPV6Endpoint(v6) => Some(match mapped_v4(&v6.address) {
            Some(v4) => IPAddress::IPV4Address(v4),
            None => IPAddress::IPV6Address(v6.address.clone()),
        }),
        SocketEndpoint::LocalEndpoint(_) => None,
    }
}

fn unmapped(address: &IPAddress) -> IPAddress {
    if let IPAddress::IPV6Address(v6) = address {
        if let Some(v4) = mapped_v4(v6) {
            return IPAddress::IPV4Address(v4);
        }
    }
    address.clone()
}

/// C++ `isLoopback(IPAddress)`: 127.0.0.0/8, and `::1`.
pub fn is_loopback(address: &IPAddress) -> bool {
    match address {
        IPAddress::IPV4Address(v4) => v4.bytes[0] == 127,
        IPAddress::IPV6Address(v6) => v6.bytes == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    }
}

/// C++ `IPAddressPrefix`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpPrefix {
    pub address: IPAddress,
    pub prefix_len: u8,
}

impl IpPrefix {
    /// C++ `parseIPAddressPrefix`: an address (a prefix of all its bits) or
    /// `address/length`. (The option's text was read by `psinode-options`
    /// with the C++ reader's rules before it gets here.)
    pub fn parse(text: &str) -> Option<IpPrefix> {
        let bits = |address: &IPAddress| match address {
            IPAddress::IPV4Address(_) => 32u8,
            IPAddress::IPV6Address(_) => 128,
        };
        match text.split_once('/') {
            None => {
                let address: IPAddress = text.parse().ok()?;
                let prefix_len = bits(&address);
                Some(IpPrefix {
                    address,
                    prefix_len,
                })
            }
            Some((address, len)) => {
                let address: IPAddress = address.parse().ok()?;
                if len.is_empty() || !len.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let prefix_len: u8 = len.parse().ok()?;
                (prefix_len <= bits(&address)).then_some(IpPrefix {
                    address,
                    prefix_len,
                })
            }
        }
    }

    /// C++ `IPAddressPrefix::contains`. In the partial byte both the
    /// address and the prefix are masked: a prefix may be written with any
    /// address inside it (`10.1.2.3/12` is `10.0.0.0/12`).
    pub fn contains(&self, address: &IPAddress) -> bool {
        let (prefix, addr): (&[u8], &[u8]) = match (&self.address, address) {
            (IPAddress::IPV4Address(p), IPAddress::IPV4Address(a)) => (&p.bytes, &a.bytes),
            (IPAddress::IPV6Address(p), IPAddress::IPV6Address(a)) => {
                if p.zone != 0 && p.zone != a.zone {
                    return false;
                }
                (&p.bytes, &a.bytes)
            }
            _ => return false,
        };
        let bytes = (self.prefix_len / 8) as usize;
        let bits = self.prefix_len % 8;
        if prefix[..bytes] != addr[..bytes] {
            return false;
        }
        if bits != 0 {
            let mask = (0xff00u32 >> bits) as u8;
            if addr[bytes] & mask != prefix[bytes] & mask {
                return false;
            }
        }
        true
    }

    /// The text `UsageConfigRow::trustedProxies` holds.
    pub fn text(&self) -> String {
        format!("{}/{}", self.address, self.prefix_len)
    }
}

/// An identity is a kind and an id. Its text form is `kind:id`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UsageIdentity {
    pub kind: UsageKind,
    pub id: String,
}

impl std::fmt::Display for UsageIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.kind.name(), self.id)
    }
}

impl UsageIdentity {
    /// `unix`, `loopback`, `node`, `unknown`; anything else is `unknown`.
    pub fn local(which: &str) -> UsageIdentity {
        UsageIdentity {
            kind: UsageKind::Local,
            id: if is_local_id(which) { which } else { "unknown" }.to_string(),
        }
    }
    pub fn account(account: AccountNumber) -> UsageIdentity {
        UsageIdentity {
            kind: UsageKind::Account,
            id: account.to_string(),
        }
    }
    /// The app host that callers with no session are counted against.
    pub fn host(account: AccountNumber) -> UsageIdentity {
        UsageIdentity {
            kind: UsageKind::Host,
            id: account.to_string(),
        }
    }
    /// A browser that is not signed in; `id` is 32 lowercase hex digits.
    pub fn visitor(id: &str) -> UsageIdentity {
        UsageIdentity {
            kind: UsageKind::Visitor,
            id: id.to_string(),
        }
    }
    /// IPv4 exact (an IPv4-mapped IPv6 address counts as IPv4); IPv6 by
    /// /64, zone dropped.
    pub fn address(address: &IPAddress) -> UsageIdentity {
        UsageIdentity {
            kind: UsageKind::Ip,
            id: address_id(address),
        }
    }
    /// The owner of a peer connection: the same address forms, kind
    /// `peer`. `peer:unix` and `peer:loopback` for local transports.
    pub fn peer(endpoint: Option<&SocketEndpoint>) -> UsageIdentity {
        let id = match endpoint {
            None => "unknown".to_string(),
            Some(endpoint) => match address_of(endpoint) {
                None => "unix".to_string(),
                Some(addr) if is_loopback(&addr) => "loopback".to_string(),
                Some(addr) => address_id(&addr),
            },
        };
        UsageIdentity {
            kind: UsageKind::Peer,
            id,
        }
    }
    pub fn aggregate(aggregate_kind: UsageKind, of: UsageKind) -> UsageIdentity {
        UsageIdentity {
            kind: aggregate_kind,
            id: of.name().to_string(),
        }
    }

    /// The identity of an unauthenticated connection.
    ///
    /// `forwarded` is what the request's Forwarded / X-Forwarded-For
    /// headers list, in order ([`forwarded_for`]). It is used only if the
    /// transport peer is a trusted proxy: then the identity is the
    /// right-most forwarded address that is not itself a trusted proxy.
    /// With no such address the identity is the transport peer:
    /// `local:unix`, `local:loopback`, or the proxy's own address. From any
    /// other peer the headers are ignored, since the client writes them.
    pub fn resolve(
        endpoint: Option<&SocketEndpoint>,
        forwarded: &[Option<IPAddress>],
        trusted_proxies: &[IpPrefix],
    ) -> UsageIdentity {
        let Some(endpoint) = endpoint else {
            return UsageIdentity::local("unknown");
        };
        let transport = address_of(endpoint);
        if is_trusted_usage_proxy_endpoint(endpoint, trusted_proxies) {
            for entry in forwarded.iter().rev() {
                // An entry that is not an address names nobody: stop at the
                // proxy that sent it.
                let Some(address) = entry else {
                    break;
                };
                if !is_trusted_usage_proxy(address, trusted_proxies) {
                    return UsageIdentity::address(address);
                }
            }
            match &transport {
                None => return UsageIdentity::local("unix"),
                Some(addr) if is_loopback(addr) => return UsageIdentity::local("loopback"),
                Some(_) => {}
            }
        }
        // (A unix socket is always trusted, so there is an address here.)
        UsageIdentity::address(&transport.expect("a transport that is not trusted has an address"))
    }

    /// Whether the id is one this kind can have, in its canonical spelling.
    pub fn is_valid(&self) -> bool {
        let id = self.id.as_str();
        if id.is_empty() || id.len() > MAX_USAGE_ID_LENGTH {
            return false;
        }
        match self.kind {
            UsageKind::Local => is_local_id(id),
            UsageKind::Ip => is_address_id(id),
            UsageKind::Account | UsageKind::Host => {
                // C++ `AccountNumber{string_view}`: text that names no
                // account is the null account.
                let account: AccountNumber = id.parse().unwrap_or_default();
                // Diagnostic hex can also represent an unassigned arithmetic
                // code. Only tagged hashes can name an account in hex.
                account.value != 0
                    && (!id.starts_with('#') || account.is_hashed())
                    && account.to_string() == id
            }
            UsageKind::Peer => matches!(id, "unix" | "loopback" | "unknown") || is_address_id(id),
            UsageKind::Visitor => {
                id.len() == 32
                    && id
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            }
            // Reserved: no id is valid until the tier exists.
            UsageKind::Guest => false,
            UsageKind::Expired | UsageKind::Overflow => {
                UsageKind::parse(id).is_some_and(|of| !of.is_aggregate())
            }
        }
    }

    /// C++ `parseUsageIdentity`: nothing unless the text is `kind:id` with
    /// a valid id.
    pub fn parse(text: &str) -> Option<UsageIdentity> {
        // The longest kind name, the separator and the longest id.
        if text.len() > 16 + MAX_USAGE_ID_LENGTH {
            return None;
        }
        let (kind, id) = text.split_once(':')?;
        let result = UsageIdentity {
            kind: UsageKind::parse(kind)?,
            id: id.to_string(),
        };
        result.is_valid().then_some(result)
    }
}

/// Whether forwarding headers are believed when they arrive from this
/// address: only from loopback or from an address inside one of the
/// configured proxy prefixes.
pub fn is_trusted_usage_proxy(address: &IPAddress, trusted_proxies: &[IpPrefix]) -> bool {
    let addr = unmapped(address);
    is_loopback(&addr) || trusted_proxies.iter().any(|prefix| prefix.contains(&addr))
}

/// The same for a transport peer; a unix socket is trusted.
pub fn is_trusted_usage_proxy_endpoint(
    endpoint: &SocketEndpoint,
    trusted_proxies: &[IpPrefix],
) -> bool {
    match address_of(endpoint) {
        Some(addr) => is_trusted_usage_proxy(&addr, trusted_proxies),
        None => true,
    }
}

/// One name per counter, in declaration order. A live record keeps its
/// counters in an array indexed by this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum UsageField {
    Requests,
    BytesIn,
    BytesOut,
    MessagesIn,
    MessagesOut,
    RequestNs,
    TrxPushed,
    TrialOk,
    TrialFailed,
    TrialNs,
    CompileNs,
    VerifyRuns,
    VerifyNs,
    CallbackNs,
}
pub const NUM_USAGE_FIELDS: usize = 14;

pub const USAGE_FIELD_NAMES: [&str; NUM_USAGE_FIELDS] = [
    "requests",
    "bytesIn",
    "bytesOut",
    "messagesIn",
    "messagesOut",
    "requestNs",
    "trxPushed",
    "trialOk",
    "trialFailed",
    "trialNs",
    "compileNs",
    "verifyRuns",
    "verifyNs",
    "callbackNs",
];

/// The counters as an array in field order, and back.
pub fn to_array(c: &UsageCounters) -> [u64; NUM_USAGE_FIELDS] {
    [
        c.requests,
        c.bytesIn,
        c.bytesOut,
        c.messagesIn,
        c.messagesOut,
        c.requestNs,
        c.trxPushed,
        c.trialOk,
        c.trialFailed,
        c.trialNs,
        c.compileNs,
        c.verifyRuns,
        c.verifyNs,
        c.callbackNs,
    ]
}
pub fn from_array(a: &[u64; NUM_USAGE_FIELDS]) -> UsageCounters {
    UsageCounters {
        requests: a[0],
        bytesIn: a[1],
        bytesOut: a[2],
        messagesIn: a[3],
        messagesOut: a[4],
        requestNs: a[5],
        trxPushed: a[6],
        trialOk: a[7],
        trialFailed: a[8],
        trialNs: a[9],
        compileNs: a[10],
        verifyRuns: a[11],
        verifyNs: a[12],
        callbackNs: a[13],
    }
}

/// C++ `operator+=`: each counter separately, saturating.
pub fn add(lhs: &mut UsageCounters, rhs: &UsageCounters) {
    let (mut a, b) = (to_array(lhs), to_array(rhs));
    for i in 0..NUM_USAGE_FIELDS {
        a[i] = a[i].saturating_add(b[i]);
    }
    *lhs = from_array(&a);
}

/// C++ `operator-`: each counter separately; a counter of `lhs` that is
/// behind `rhs` gives zero.
pub fn sub(lhs: &UsageCounters, rhs: &UsageCounters) -> UsageCounters {
    let (mut a, b) = (to_array(lhs), to_array(rhs));
    for i in 0..NUM_USAGE_FIELDS {
        a[i] = a[i].saturating_sub(b[i]);
    }
    from_array(&a)
}

pub fn is_zero(counters: &UsageCounters) -> bool {
    *counters == UsageCounters::default()
}

/// How much a record used, as one number: what retention grows with.
///
/// One unit = one request, one inbound websocket message, one pushed
/// transaction, one millisecond of node time (request + trial + compile +
/// verify + callback), or 64 KiB transferred (in + out).
pub fn usage_units(total: &UsageCounters) -> u64 {
    let time = [
        total.requestNs,
        total.trialNs,
        total.compileNs,
        total.verifyNs,
        total.callbackNs,
    ]
    .into_iter()
    .fold(0u64, u64::saturating_add);
    [
        total.requests,
        total.messagesIn,
        total.trxPushed,
        time / 1_000_000,
    ]
    .into_iter()
    .fold(
        total.bytesIn.saturating_add(total.bytesOut) / 65536,
        u64::saturating_add,
    )
}

/// How long a record is kept after it was last seen (seconds):
/// `min(max, base + per_unit * usage_units(total))`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRetention {
    /// usage-retention-base: one hour
    pub base: u64,
    /// usage-retention-per-unit: one minute
    pub per_unit: u64,
    /// usage-retention-max: thirty days
    pub max: u64,
}

impl Default for UsageRetention {
    fn default() -> UsageRetention {
        UsageRetention {
            base: 3600,
            per_unit: 60,
            max: 30 * 24 * 3600,
        }
    }
}

impl UsageRetention {
    pub fn seconds(&self, total: &UsageCounters) -> u64 {
        self.max.min(
            self.base
                .saturating_add(self.per_unit.saturating_mul(usage_units(total))),
        )
    }
}

// ── Forwarded / X-Forwarded-For (C++ HttpHeaders.cpp) ───────────────────────

/// C++ `findSeparator`: the first `ch` that is not inside a double-quoted
/// string, or the end.
fn find_separator(s: &[u8], mut pos: usize, ch: u8) -> usize {
    let end = s.len();
    while pos != end {
        if s[pos] == ch {
            return pos;
        } else if s[pos] == b'"' {
            pos += 1;
            loop {
                if pos == end {
                    return pos;
                }
                if s[pos] == b'\\' {
                    pos += 1;
                    if pos == end {
                        return pos;
                    }
                } else if s[pos] == b'"' {
                    break;
                }
                pos += 1;
            }
        }
        pos += 1;
    }
    pos
}

/// C++ `QSplit`: the parts of `s` between separators (a text with no
/// separator, also the empty text, is one part).
fn qsplit(s: &[u8], ch: u8) -> Vec<&[u8]> {
    let mut parts = Vec::new();
    let mut start = 0;
    loop {
        let pos = find_separator(s, start, ch);
        parts.push(&s[start..pos]);
        if pos == s.len() {
            return parts;
        }
        start = pos + 1;
    }
}

fn trim_ws(s: &[u8]) -> &[u8] {
    let is_ws = |c: &u8| *c == b' ' || *c == b'\t';
    let Some(low) = s.iter().position(|c| !is_ws(c)) else {
        return &[];
    };
    let high = s.iter().rposition(|c| !is_ws(c)).expect("there is one");
    &s[low..=high]
}

fn unquote(input: &[u8]) -> Option<Vec<u8>> {
    if input.first() != Some(&b'"') {
        return None;
    }
    let mut result = Vec::new();
    let (mut escape, mut done) = (false, false);
    for &ch in &input[1..] {
        if done {
            return None;
        }
        if escape {
            escape = false;
            result.push(ch);
        } else if ch == b'\\' {
            escape = true;
        } else if ch == b'"' {
            done = true;
        } else {
            result.push(ch);
        }
    }
    (!escape && done).then_some(result)
}

fn is_token(s: &[u8]) -> bool {
    !s.is_empty()
        && s.iter()
            .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(c))
}

/// port or obfport
fn validate_port(port: &[u8]) -> bool {
    if port.first() == Some(&b'_') {
        port.len() >= 2
            && port[1..]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(c))
    } else {
        // std::from_chars into a uint16_t, all of the text
        !port.is_empty()
            && port.iter().all(|c| c.is_ascii_digit())
            && std::str::from_utf8(port)
                .ok()
                .and_then(|p| p.parse::<u64>().ok())
                .is_some_and(|v| v <= 65535)
    }
}

fn parse_v4(text: &[u8]) -> Option<IPAddress> {
    match std::str::from_utf8(text).ok()?.parse::<IPAddress>() {
        Ok(addr @ IPAddress::IPV4Address(_)) => Some(addr),
        _ => None,
    }
}
fn parse_v6(text: &[u8]) -> Option<IPAddress> {
    match std::str::from_utf8(text).ok()?.parse::<IPAddress>() {
        Ok(addr @ IPAddress::IPV6Address(_)) => Some(addr),
        _ => None,
    }
}

/// Forwarded "for" and "by"
fn parse_node_id(value: &[u8]) -> Option<IPAddress> {
    if value.first() == Some(&b'[') {
        let pos = value.iter().position(|c| *c == b']')?;
        if pos + 1 != value.len() && (value[pos + 1] != b':' || !validate_port(&value[pos + 2..])) {
            return None;
        }
        parse_v6(&value[1..pos])
    } else {
        match value.iter().position(|c| *c == b':') {
            Some(pos) => {
                if !validate_port(&value[pos + 1..]) {
                    return None;
                }
                parse_v4(&value[..pos])
            }
            None => parse_v4(value),
        }
    }
}

fn parse_forwarded_param(forwarded: &[u8], param: &str) -> Option<Vec<u8>> {
    let mut result = None;
    let mut names: Vec<&[u8]> = Vec::new();
    for kv in qsplit(forwarded, b';') {
        let pos = kv.iter().position(|c| *c == b'=')?;
        let (key, value) = (&kv[..pos], &kv[pos + 1..]);
        let q = unquote(value);
        if q.is_none() && !is_token(value) {
            return None;
        }
        if names.iter().any(|k| k.eq_ignore_ascii_case(key)) {
            return None;
        }
        names.push(key);
        if key.eq_ignore_ascii_case(param.as_bytes()) {
            result = Some(q.unwrap_or_else(|| value.to_vec()));
        }
    }
    result
}

/// C++ `psibase::forwardedFor`: what a request's forwarding headers list.
/// `headers` are (name, value) in the request's order. Every element of
/// every `Forwarded` header first, then every element of every
/// `X-Forwarded-For`; an element that names no address is `None`.
pub fn forwarded_for<'a>(
    headers: impl Iterator<Item = (&'a str, &'a [u8])> + Clone,
) -> Vec<Option<IPAddress>> {
    let mut result = Vec::new();
    for (name, value) in headers.clone() {
        if name.eq_ignore_ascii_case("forwarded") {
            for element in qsplit(value, b',') {
                result.push(
                    parse_forwarded_param(trim_ws(element), "for").and_then(|v| parse_node_id(&v)),
                );
            }
        }
    }
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("x-forwarded-for") {
            for element in qsplit(value, b',') {
                result.push(
                    std::str::from_utf8(trim_ws(element))
                        .ok()
                        .and_then(|text| text.parse::<IPAddress>().ok()),
                );
            }
        }
    }
    result
}
