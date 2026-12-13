//! IP addresses and prefixes as `usage-trusted-proxy` takes them
//! (`libraries/psibase/common/src/SocketInfo.cpp:123-460`, `parseIPAddress`
//! and `parseIPAddressPrefix`). A port of the C++ reader: what it accepts is
//! not quite what a standard library accepts (leading zeros, hexadecimal
//! groups of any length, a numeric zone).

/// `std::from_chars` for an unsigned decimal or hexadecimal number: the
/// value and how many characters it took
fn from_chars(text: &[u8], radix: u32, max: u64) -> Option<(u64, usize)> {
    let mut value: u64 = 0;
    let mut len = 0;
    for &c in text {
        let Some(digit) = (c as char).to_digit(radix) else {
            break;
        };
        value = value.checked_mul(radix as u64)?.checked_add(digit as u64)?;
        if value > max {
            // result_out_of_range
            return None;
        }
        len += 1;
    }
    if len == 0 {
        None
    } else {
        Some((value, len))
    }
}

fn parse_ipv4_impl(text: &[u8], pos: &mut usize, out: &mut [u8]) -> bool {
    for (n, byte) in out.iter_mut().enumerate() {
        if n != 0 {
            if text.get(*pos) != Some(&b'.') {
                // (the C++ steps over the character it refuses; nothing
                // looks at the position afterwards)
                return false;
            }
            *pos += 1;
        }
        let Some((value, len)) = from_chars(&text[*pos..], 10, 255) else {
            return false;
        };
        *byte = value as u8;
        *pos += len;
    }
    true
}

/// An address: 4 or 16 bytes, and the zone of an IPv6 address
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpAddress {
    V4([u8; 4]),
    V6([u8; 16], u32),
}

impl IpAddress {
    pub fn bits(&self) -> u8 {
        match self {
            IpAddress::V4(_) => 32,
            IpAddress::V6(..) => 128,
        }
    }
}

fn parse_ipv6(text: &[u8]) -> Option<IpAddress> {
    let end = text.len();
    let mut bytes = [0u8; 16];
    let mut zone = 0u32;
    let mut elided_pos = 16usize;
    let mut i = 0usize;
    let mut pos = 0usize;
    while pos != end {
        if i != 0 {
            if text[pos] == b']' || text[pos] == b'%' {
                break;
            }
            let c = text[pos];
            pos += 1;
            if c != b':' {
                return None;
            }
        }
        // Handle '::'. If this isn't at the beginning, we've already
        // consumed one ':'.
        if pos != end && text[pos] == b':' {
            // Only one '::', and it stands for at least one group
            if elided_pos < 16 || i >= 16 {
                return None;
            }
            elided_pos = i;
            pos += 1;
            if i == 0 {
                if pos == end || text[pos] != b':' {
                    return None;
                }
                pos += 1;
            }
            // The address may end with '::' ("::", "1::", "fe80::%3")
            if pos == end || text[pos] == b']' || text[pos] == b'%' {
                break;
            }
        }
        if i >= 16 {
            return None;
        }
        let (v, len) = from_chars(&text[pos..], 16, 0xffff)?;
        // Handle mapped IPV4 addresses. The hexadecimal reading of the
        // first decimal group is nonsense; only where it ended matters.
        if text.get(pos + len) == Some(&b'.') {
            if i > 12 || (i < 12 && elided_pos >= 16) {
                return None;
            }
            if !parse_ipv4_impl(text, &mut pos, &mut bytes[i..i + 4]) {
                return None;
            }
            i += 4;
            // The IPv4 part is the end of the address
            if pos != end && text[pos] != b']' && text[pos] != b'%' {
                return None;
            }
            break;
        }
        pos += len;
        bytes[i] = (v >> 8) as u8;
        bytes[i + 1] = (v & 0xff) as u8;
        i += 2;
    }
    // Check that we actually filled the whole address
    if elided_pos > i {
        return None;
    }
    // move digits after :: to the end
    let tail = i - elided_pos;
    bytes.copy_within(elided_pos..i, 16 - tail);
    bytes[elided_pos..16 - tail].fill(0);
    // zone id
    if pos != end && text[pos] == b'%' {
        pos += 1;
        let (value, len) = from_chars(&text[pos..], 10, u32::MAX as u64)?;
        zone = value as u32;
        pos += len;
    }
    if pos != end {
        return None;
    }
    Some(IpAddress::V6(bytes, zone))
}

/// C++ `parseIPAddress`
pub fn parse_ip_address(s: &str) -> Option<IpAddress> {
    let text = s.as_bytes();
    let mut v4 = [0u8; 4];
    let mut pos = 0;
    if parse_ipv4_impl(text, &mut pos, &mut v4) && pos == text.len() {
        return Some(IpAddress::V4(v4));
    }
    parse_ipv6(text)
}

/// C++ `parseIPAddressPrefix`: an address (a prefix of all its bits) or
/// `address/length`
pub fn parse_ip_address_prefix(s: &str) -> Option<(IpAddress, u8)> {
    match s.find('/') {
        None => {
            let addr = parse_ip_address(s)?;
            let bits = addr.bits();
            Some((addr, bits))
        }
        Some(pos) => {
            let addr = parse_ip_address(&s[..pos])?;
            let rest = &s.as_bytes()[pos + 1..];
            let (len, used) = from_chars(rest, 10, 255)?;
            if used != rest.len() || len as u8 > addr.bits() {
                return None;
            }
            Some((addr, len as u8))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes() {
        for ok in [
            "10.0.0.0/8",
            "127.0.0.1",
            "0.0.0.0/0",
            "1.2.3.4/32",
            "::1",
            "::",
            "fe80::/10",
            "::/0",
            "2001:db8::1/128",
            "::ffff:10.0.0.1",
            "::ffff:10.0.0.1/104",
            "1:2:3:4:5:6:7:8",
            "fe80::1%3",
            "010.0.0.1",
            "1::",
            "00001::1",
        ] {
            assert!(parse_ip_address_prefix(ok).is_some(), "{ok}");
        }
        for bad in [
            "",
            "10.0.0.0/33",
            "10.0.0/8",
            "256.0.0.1",
            "10.0.0.1/",
            "10.0.0.1/x",
            "::1/129",
            "1:2:3:4:5:6:7",
            "1:2:3:4:5:6:7:8:9",
            "1::2::3",
            "localhost",
            "[::1]",
            "10.0.0.1 ",
            ":::",
            "1:2:3:4:5:6:7:1.2.3.4",
            "::1.2.3",
            "fffff::1",
            "::1%",
            "10.0.0.0/8/9",
        ] {
            assert!(parse_ip_address_prefix(bad).is_none(), "{bad}");
        }
        assert_eq!(
            parse_ip_address("::ffff:1.2.3.4"),
            Some(IpAddress::V6(
                [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 1, 2, 3, 4],
                0
            ))
        );
        assert_eq!(
            parse_ip_address("1::2"),
            Some(IpAddress::V6(
                [0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2],
                0
            ))
        );
    }
}
