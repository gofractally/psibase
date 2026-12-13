//! Where the node listens (`libraries/psibase_http/http.cpp:260-423`,
//! `listen_spec`): the `--listen` values, their text in the config file and
//! their JSON in the host configuration.
//!
//! ```text
//! 8080                  every IPv4 address, port 8080
//! 127.0.0.1:8080        an address and a port (the port defaults to 80)
//! [::1]:8080            an IPv6 address
//! http://127.0.0.1:8080/
//! https://0.0.0.0:8443  TLS (the port defaults to 443)
//! /run/psinode.sock     anything with a '/': a unix socket
//! ```
//!
//! Addresses are read and written by the system's `inet_pton` and
//! `inet_ntop`, as Boost.Asio does, so that the same texts are accepted and
//! printed.

use std::ffi::{CStr, CString};

// <arpa/inet.h>. The libc crate does not declare these for every target.
extern "C" {
    fn inet_pton(af: libc::c_int, src: *const libc::c_char, dst: *mut libc::c_void) -> libc::c_int;
    fn inet_ntop(
        af: libc::c_int,
        src: *const libc::c_void,
        dst: *mut libc::c_char,
        size: libc::socklen_t,
    ) -> *const libc::c_char;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Address {
    V4([u8; 4]),
    /// The address and its scope id
    V6([u8; 16], u32),
}

fn inet_pton4(text: &str) -> Option<[u8; 4]> {
    let c = CString::new(text).ok()?;
    let mut out = [0u8; 4];
    // SAFETY: inet_pton writes 4 bytes for AF_INET into out, which has 4.
    let ok = unsafe { inet_pton(libc::AF_INET, c.as_ptr(), out.as_mut_ptr().cast()) };
    (ok == 1).then_some(out)
}

/// `boost::asio::ip::make_address_v6`: `inet_pton`, with an optional
/// `%scope` that is an interface name (for link-local addresses) or a
/// number
fn inet_pton6(text: &str) -> Option<([u8; 16], u32)> {
    let (addr, scope) = match text.split_once('%') {
        Some((addr, scope)) => (addr, Some(scope)),
        None => (text, None),
    };
    let c = CString::new(addr).ok()?;
    let mut out = [0u8; 16];
    // SAFETY: inet_pton writes 16 bytes for AF_INET6 into out, which has 16.
    let ok = unsafe { inet_pton(libc::AF_INET6, c.as_ptr(), out.as_mut_ptr().cast()) };
    if ok != 1 {
        return None;
    }
    let mut scope_id = 0u32;
    if let Some(scope) = scope {
        let link_local = out[0] == 0xfe && (out[1] & 0xc0) == 0x80;
        let multicast_link_local = out[0] == 0xff && (out[1] & 0x0f) == 0x02;
        if link_local || multicast_link_local {
            if let Ok(name) = CString::new(scope) {
                // SAFETY: name is a NUL-terminated string.
                scope_id = unsafe { libc::if_nametoindex(name.as_ptr()) };
            }
        }
        if scope_id == 0 {
            // atoi
            let digits: String = scope.chars().take_while(|c| c.is_ascii_digit()).collect();
            scope_id = digits.parse().unwrap_or(0);
        }
    }
    Some((out, scope_id))
}

/// `boost::asio::ip::make_address`: IPv6 first, then IPv4
fn make_address(text: &str) -> Option<Address> {
    if let Some((addr, scope)) = inet_pton6(text) {
        return Some(Address::V6(addr, scope));
    }
    inet_pton4(text).map(Address::V4)
}

impl std::fmt::Display for Address {
    /// `boost::asio::ip::address::to_string`: `inet_ntop`, and `%scope`
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut buf = [0 as libc::c_char; 64];
        let (family, src): (libc::c_int, *const libc::c_void) = match self {
            Address::V4(bytes) => (libc::AF_INET, bytes.as_ptr().cast()),
            Address::V6(bytes, _) => (libc::AF_INET6, bytes.as_ptr().cast()),
        };
        // SAFETY: src points at 4 or 16 bytes as the family requires; buf
        // is larger than INET6_ADDRSTRLEN and its length is passed.
        let text = unsafe {
            if inet_ntop(family, src, buf.as_mut_ptr(), buf.len() as libc::socklen_t).is_null() {
                return Err(std::fmt::Error);
            }
            CStr::from_ptr(buf.as_ptr())
        };
        f.write_str(&text.to_string_lossy())?;
        if let Address::V6(bytes, scope) = self {
            if *scope != 0 {
                let link_local = bytes[0] == 0xfe && (bytes[1] & 0xc0) == 0x80;
                let multicast_link_local = bytes[0] == 0xff && (bytes[1] & 0x0f) == 0x02;
                let mut name = [0 as libc::c_char; libc::IF_NAMESIZE + 1];
                // SAFETY: name has room for IF_NAMESIZE characters and a NUL.
                let named = (link_local || multicast_link_local)
                    && !unsafe { libc::if_indextoname(*scope, name.as_mut_ptr()) }.is_null();
                if named {
                    // SAFETY: if_indextoname wrote a NUL-terminated name.
                    let name = unsafe { CStr::from_ptr(name.as_ptr()) };
                    write!(f, "%{}", name.to_string_lossy())?;
                } else {
                    write!(f, "%{scope}")?;
                }
            }
        }
        Ok(())
    }
}

/// C++ `http::listen_spec`
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenSpec {
    Http(Address, u16),
    Https(Address, u16),
    /// The path of a unix socket
    Local(String),
}

/// The longest path of a unix socket: one less than `sun_path` holds
/// (Boost.Asio refuses a longer one)
fn max_local_path() -> usize {
    // SAFETY: a zeroed sockaddr_un is a valid value; only its size is used.
    let addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    addr.sun_path.len() - 1
}

/// `std::from_chars` for a port that must be the whole text
fn parse_port(text: &str) -> Option<u16> {
    if text.is_empty() || !text.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn parse_listen_tcp(s: &str, secure: bool) -> Option<(Address, u16)> {
    let mut port = if secure { 443 } else { 80 };
    let addr;
    if let Some(rest) = s.strip_prefix('[') {
        let end = rest.find(']')?;
        let (a, scope) = inet_pton6(&rest[..end])?;
        addr = Address::V6(a, scope);
        let after = &rest[end + 1..];
        if !after.is_empty() {
            port = parse_port(after.strip_prefix(':')?)?;
        }
    } else if let Some(a) = make_address(s) {
        addr = a;
    } else {
        match s.rfind(':') {
            None => {
                addr = Address::V4([0, 0, 0, 0]);
                port = parse_port(s)?;
            }
            Some(pos) => {
                addr = Address::V4(inet_pton4(&s[..pos])?);
                port = parse_port(&s[pos + 1..])?;
            }
        }
    }
    Some((addr, port))
}

impl ListenSpec {
    /// C++ `parse_listen`. `None` for what the C++ throws on: psinode
    /// reports it as an invalid option value.
    pub fn parse(s: &str) -> Option<ListenSpec> {
        if let Some(host) = s.strip_prefix("http://") {
            let host = host.strip_suffix('/').unwrap_or(host);
            parse_listen_tcp(host, false).map(|(a, p)| ListenSpec::Http(a, p))
        } else if let Some(host) = s.strip_prefix("https://") {
            let host = host.strip_suffix('/').unwrap_or(host);
            parse_listen_tcp(host, true).map(|(a, p)| ListenSpec::Https(a, p))
        } else if s.contains('/') {
            (s.len() <= max_local_path() && !s.contains('\0'))
                .then(|| ListenSpec::Local(s.to_string()))
        } else {
            parse_listen_tcp(s, false).map(|(a, p)| ListenSpec::Http(a, p))
        }
    }

    /// The JSON form (C++ `any_listen_spec`): `{"protocol":"http"|"https",
    /// "path":null,"address":…,"port":…}` or `{"protocol":"local",
    /// "path":…,"address":null,"port":null}`
    pub fn to_json(&self) -> psio::json::JsonValue {
        use psio::json::{JsonNumber, JsonValue};
        let null = || JsonValue::from(None::<String>);
        let mut out = JsonValue::from(Vec::<(String, JsonValue)>::new());
        match self {
            ListenSpec::Http(addr, port) | ListenSpec::Https(addr, port) => {
                let secure = matches!(self, ListenSpec::Https(..));
                out.set("protocol", if secure { "https" } else { "http" });
                out.set("path", null());
                out.set("address", addr.to_string());
                out.set(
                    "port",
                    JsonNumber::new(port.to_string()).expect("digits are a number"),
                );
            }
            ListenSpec::Local(path) => {
                out.set("protocol", "local");
                out.set("path", path.as_str());
                out.set("address", null());
                out.set("port", null());
            }
        }
        out
    }

    /// C++ `from_any_listen_spec`. The error texts are the C++ ones.
    pub fn from_json(json: &psio::json::JsonValue) -> Result<ListenSpec, String> {
        let member = |name: &str| json.find(name).filter(|v| !v.is_null());
        let string = |name: &str| -> Result<Option<&str>, String> {
            match member(name) {
                None => Ok(None),
                Some(v) => v
                    .as_str()
                    .map(Some)
                    .ok_or_else(|| format!("listen: {name}: expected a string")),
            }
        };
        if json.as_object().is_none() {
            return Err("listen: expected an object".into());
        }
        let protocol = string("protocol")?.unwrap_or_default();
        let endpoint = || -> Result<(Address, u16), String> {
            let address = string("address")?.ok_or("listen: address expected")?;
            let port = member("port").ok_or("listen: port expected")?;
            let port = port
                .as_number()
                .and_then(|n| n.as_u64())
                .and_then(|n| u16::try_from(n).ok())
                .ok_or("listen: port: expected a number up to 65535")?;
            let addr = make_address(address)
                .ok_or_else(|| format!("listen: invalid address: {address}"))?;
            Ok((addr, port))
        };
        match protocol {
            "http" => endpoint().map(|(a, p)| ListenSpec::Http(a, p)),
            "https" => endpoint().map(|(a, p)| ListenSpec::Https(a, p)),
            "local" => {
                let path = string("path")?.ok_or("listen: path expected")?;
                Ok(ListenSpec::Local(path.to_string()))
            }
            other => Err(format!("listen: unknown protocol: {other}")),
        }
    }
}

impl std::fmt::Display for ListenSpec {
    /// C++ `to_string(const listen_spec&)`: what is written to the config
    /// file
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let endpoint = |f: &mut std::fmt::Formatter<'_>, addr: &Address, port: u16| match addr {
            Address::V4(_) => write!(f, "{addr}:{port}"),
            Address::V6(..) => write!(f, "[{addr}]:{port}"),
        };
        match self {
            ListenSpec::Http(addr, port) => endpoint(f, addr, *port),
            ListenSpec::Https(addr, port) => {
                f.write_str("https://")?;
                endpoint(f, addr, *port)
            }
            ListenSpec::Local(path) => {
                if !path.contains('/') {
                    f.write_str("./")?;
                }
                f.write_str(path)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Option<String> {
        ListenSpec::parse(s).map(|l| l.to_string())
    }

    #[test]
    fn parse_and_print() {
        assert_eq!(p("8080").as_deref(), Some("0.0.0.0:8080"));
        assert_eq!(p("127.0.0.1:8080").as_deref(), Some("127.0.0.1:8080"));
        assert_eq!(p("127.0.0.1").as_deref(), Some("127.0.0.1:80"));
        assert_eq!(p("::1").as_deref(), Some("[::1]:80"));
        assert_eq!(p("[::1]:8080").as_deref(), Some("[::1]:8080"));
        assert_eq!(p("[::]").as_deref(), Some("[::]:80"));
        assert_eq!(
            p("http://127.0.0.1:8080/").as_deref(),
            Some("127.0.0.1:8080")
        );
        assert_eq!(p("http://8080").as_deref(), Some("0.0.0.0:8080"));
        assert_eq!(p("https://0.0.0.0").as_deref(), Some("https://0.0.0.0:443"));
        assert_eq!(
            p("https://[::1]:8443/").as_deref(),
            Some("https://[::1]:8443")
        );
        assert_eq!(p("/tmp/socket").as_deref(), Some("/tmp/socket"));
        assert_eq!(p("./socket").as_deref(), Some("./socket"));
        for bad in [
            "",
            "localhost:8080",
            "localhost",
            ":8080",
            "127.0.0.1:",
            "65536",
            "-1",
            "1.2.3.4:x",
            "[::1",
            "[::1]8080",
            "[::1]:",
            "8080 ",
            "http://localhost/",
            "0x50",
            "+80",
        ] {
            assert_eq!(p(bad), None, "{bad}");
        }
        assert!(ListenSpec::parse(&format!("/{}", "x".repeat(200))).is_none());
    }

    #[test]
    fn json() {
        let text = |l: &ListenSpec| psio::json::encode::<psio::json::IJson, _>(&l.to_json());
        let tcp = ListenSpec::parse("https://127.0.0.1:8443").unwrap();
        assert_eq!(
            text(&tcp),
            r#"{"protocol":"https","path":null,"address":"127.0.0.1","port":8443}"#
        );
        let local = ListenSpec::parse("/tmp/s").unwrap();
        assert_eq!(
            text(&local),
            r#"{"protocol":"local","path":"/tmp/s","address":null,"port":null}"#
        );
        for spec in [tcp, local, ListenSpec::parse("[::1]:1").unwrap()] {
            assert_eq!(ListenSpec::from_json(&spec.to_json()).unwrap(), spec);
        }
        let j = |t: &str| {
            ListenSpec::from_json(&psio::json::decode::<psio::json::IJson, _>(t).unwrap())
        };
        assert_eq!(
            j(r#"{"protocol":"http","port":1}"#).unwrap_err(),
            "listen: address expected"
        );
        assert_eq!(
            j(r#"{"protocol":"http","address":"::"}"#).unwrap_err(),
            "listen: port expected"
        );
        assert_eq!(
            j(r#"{"protocol":"http","address":"x","port":1}"#).unwrap_err(),
            "listen: invalid address: x"
        );
        assert_eq!(
            j(r#"{"protocol":"local"}"#).unwrap_err(),
            "listen: path expected"
        );
        assert_eq!(
            j(r#"{"protocol":"ftp"}"#).unwrap_err(),
            "listen: unknown protocol: ftp"
        );
    }
}
