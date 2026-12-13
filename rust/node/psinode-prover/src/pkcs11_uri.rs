//! PKCS #11 URIs (RFC 7512) as the C++ node reads and writes them
//! (`libraries/psibase/native/src/pkcs11.cpp:896-1289`).
//!
//! The node names a token by the URI [`make_uri`] builds from its
//! `CK_TOKEN_INFO`; that string is the `id` of a device in
//! `/native/admin/keys/devices`, the `device` of the unlock and lock
//! requests, and (in a key) what the stored PIN is filed under in the
//! secrets file. So it has to be the same text byte for byte.
//!
//! This module needs no PKCS #11 library and is always built.

use crate::Error;

/// `CK_VERSION`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub major: u8,
    pub minor: u8,
}

/// `CKO_*` of the `type` attribute
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectClass {
    Data,
    Certificate,
    PublicKey,
    PrivateKey,
    SecretKey,
}

/// The identification of a library (`CK_INFO`), with the padding of its
/// fixed-size fields removed ([`get_string`])
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryInfo {
    pub manufacturer_id: String,
    pub library_description: String,
    pub library_version: (u8, u8),
}

/// The identification of a slot (`CK_SLOT_INFO`)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotInfo {
    pub slot_description: String,
    pub manufacturer_id: String,
}

/// The identification of a token (`CK_TOKEN_INFO`)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenInfo {
    pub label: String,
    pub manufacturer_id: String,
    pub model: String,
    pub serial_number: String,
}

/// C++ `pkcs11::URI`
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uri {
    // module
    pub module_path: Option<Vec<u8>>,
    pub pin_value: Option<Vec<u8>>,
    // lib
    pub library_manufacturer: Option<Vec<u8>>,
    pub library_description: Option<Vec<u8>>,
    pub library_version: Option<Version>,
    // slot
    pub slot_manufacturer: Option<Vec<u8>>,
    pub slot_description: Option<Vec<u8>>,
    pub slot_id: Option<u64>,
    // token
    pub token: Option<Vec<u8>>,
    pub serial: Option<Vec<u8>>,
    pub manufacturer: Option<Vec<u8>>,
    pub model: Option<Vec<u8>>,
    // object
    pub id: Option<Vec<u8>>,
    pub object: Option<Vec<u8>>,
    pub type_: Option<ObjectClass>,
}

fn unreserved(ch: u8) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'.' | b'_' | b'~')
}

fn pchar(ch: u8) -> bool {
    unreserved(ch)
        || matches!(
            ch,
            b':' | b'['
                | b']'
                | b'@'
                | b'!'
                | b'$'
                | b'\''
                | b'('
                | b')'
                | b'*'
                | b'+'
                | b','
                | b'='
        )
}

fn err<T>(text: impl Into<String>) -> Result<T, Error> {
    Err(Error::Pkcs11Uri(text.into()))
}

fn unhex_char(ch: u8) -> Result<u8, Error> {
    match ch {
        b'0'..=b'9' => Ok(ch - b'0'),
        b'a'..=b'f' => Ok(ch - b'a' + 10),
        b'A'..=b'F' => Ok(ch - b'A' + 10),
        _ => err("Expected hex digit"),
    }
}

fn parse_hex_char(uri: &mut &[u8]) -> Result<u8, Error> {
    if uri.len() < 2 {
        return err("Expected hex digit");
    }
    let result = (unhex_char(uri[0])? << 4) | unhex_char(uri[1])?;
    *uri = &uri[2..];
    Ok(result)
}

/// A percent-encoded string: `extra` are the characters allowed unencoded
/// besides `pchar` (C++ `parsePStr`, `parseQStr`).
fn parse_str(uri: &mut &[u8], extra: &[u8]) -> Result<Vec<u8>, Error> {
    let mut result = Vec::new();
    while let Some(&ch) = uri.first() {
        if ch == b'%' {
            *uri = &uri[1..];
            result.push(parse_hex_char(uri)?);
        } else if pchar(ch) || extra.contains(&ch) {
            *uri = &uri[1..];
            result.push(ch);
        } else {
            break;
        }
    }
    Ok(result)
}

fn parse_literal(uri: &mut &[u8], prefix: &str) -> bool {
    if uri.starts_with(prefix.as_bytes()) {
        *uri = &uri[prefix.len()..];
        true
    } else {
        false
    }
}

/// C++ `parseInt<T>`: `std::from_chars`, so digits only and a value that
/// fits.
fn parse_int(uri: &mut &[u8], max: u64) -> Result<u64, Error> {
    let digits = uri.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return err("Expected integer");
    }
    let mut value = 0u64;
    for &c in &uri[..digits] {
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add((c - b'0') as u64))
            .filter(|v| *v <= max)
            .ok_or_else(|| Error::Pkcs11Uri("Expected integer".into()))?;
    }
    *uri = &uri[digits..];
    Ok(value)
}

fn parse_version(uri: &mut &[u8]) -> Result<Version, Error> {
    let major = parse_int(uri, u8::MAX as u64)? as u8;
    let minor = if parse_literal(uri, ".") {
        parse_int(uri, u8::MAX as u64)? as u8
    } else {
        0
    };
    Ok(Version { major, minor })
}

fn unknown_attribute<T>(uri: &[u8]) -> Result<T, Error> {
    match uri.iter().position(|&c| c == b'=') {
        None => err("Expected attribute"),
        Some(pos) => err(format!(
            "Unknown attribute: {}",
            String::from_utf8_lossy(&uri[..pos])
        )),
    }
}

fn set<T>(slot: &mut Option<T>, value: T, name: &str) -> Result<(), Error> {
    if slot.is_some() {
        return err(format!("Duplicate {name} attribute"));
    }
    *slot = Some(value);
    Ok(())
}

fn parse_p_attr(uri: &mut &[u8], out: &mut Uri) -> Result<(), Error> {
    const EXTRA: &[u8] = b"&";
    if parse_literal(uri, "library-manufacturer=") {
        // The C++ tests libraryDescription here (pkcs11.cpp:1034), so a
        // repeated library-manufacturer replaces the first, and one after a
        // library-description is refused. Kept: the accepted set is the
        // interface.
        if out.library_description.is_some() {
            return err("Duplicate library-manufacturer attribute");
        }
        out.library_manufacturer = Some(parse_str(uri, EXTRA)?);
    } else if parse_literal(uri, "library-description=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.library_description, v?, "library-description")?;
    } else if parse_literal(uri, "library-version=") {
        if out.library_version.is_some() {
            return err("Duplicate library-version attribute");
        }
        out.library_version = Some(parse_version(uri)?);
    } else if parse_literal(uri, "slot-manufacturer=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.slot_manufacturer, v?, "slot-manufacturer")?;
    } else if parse_literal(uri, "slot-description=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.slot_description, v?, "slot-description")?;
    } else if parse_literal(uri, "slot-id=") {
        if out.slot_id.is_some() {
            return err("Duplicate slot-id attribute");
        }
        out.slot_id = Some(parse_int(uri, u64::MAX)?);
    } else if parse_literal(uri, "token=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.token, v?, "token")?;
    } else if parse_literal(uri, "serial=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.serial, v?, "serial")?;
    } else if parse_literal(uri, "manufacturer=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.manufacturer, v?, "manufacturer")?;
    } else if parse_literal(uri, "model=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.model, v?, "model")?;
    } else if parse_literal(uri, "id=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.id, v?, "id")?;
    } else if parse_literal(uri, "object=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.object, v?, "object")?;
    } else if parse_literal(uri, "type=") {
        if out.type_.is_some() {
            return err("Duplicate type attribute");
        }
        out.type_ = Some(if parse_literal(uri, "public") {
            ObjectClass::PublicKey
        } else if parse_literal(uri, "private") {
            ObjectClass::PrivateKey
        } else if parse_literal(uri, "cert") {
            ObjectClass::Certificate
        } else if parse_literal(uri, "secret-key") {
            ObjectClass::SecretKey
        } else if parse_literal(uri, "data") {
            ObjectClass::Data
        } else {
            return err("invalid type");
        });
    } else {
        return unknown_attribute(uri);
    }
    Ok(())
}

fn parse_q_attr(uri: &mut &[u8], out: &mut Uri) -> Result<(), Error> {
    const EXTRA: &[u8] = b"/?|";
    if parse_literal(uri, "module-path=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.module_path, v?, "module-path")?;
    } else if parse_literal(uri, "pin-value=") {
        let v = parse_str(uri, EXTRA);
        set(&mut out.pin_value, v?, "pin-value")?;
    } else {
        return unknown_attribute(uri);
    }
    Ok(())
}

impl Uri {
    /// C++ `URI::URI(std::string_view)`. The error texts are the C++ ones.
    pub fn parse(text: &str) -> Result<Uri, Error> {
        let mut uri = text.as_bytes();
        let mut out = Uri::default();
        if !parse_literal(&mut uri, "pkcs11:") {
            return err(format!(
                "Invalid PKCS #11 URI, expected 'pkcs11:...', got: '{text}'"
            ));
        }
        // path
        if !uri.is_empty() && !uri.starts_with(b"?") {
            loop {
                parse_p_attr(&mut uri, &mut out)?;
                if !parse_literal(&mut uri, ";") {
                    break;
                }
            }
        }
        // query
        if parse_literal(&mut uri, "?") && !uri.is_empty() {
            loop {
                parse_q_attr(&mut uri, &mut out)?;
                if !parse_literal(&mut uri, "&") {
                    break;
                }
            }
        }
        if !uri.is_empty() {
            return err("Expected end of URI");
        }
        Ok(out)
    }

    pub fn matches_library(&self, info: &LibraryInfo) -> bool {
        let same = |a: &Option<Vec<u8>>, b: &str| a.as_deref().map_or(true, |a| a == b.as_bytes());
        same(&self.library_description, &info.library_description)
            && same(&self.library_manufacturer, &info.manufacturer_id)
            && self
                .library_version
                .map_or(true, |v| (v.major, v.minor) == info.library_version)
    }

    pub fn matches_slot(&self, slot: u64, info: &SlotInfo) -> bool {
        let same = |a: &Option<Vec<u8>>, b: &str| a.as_deref().map_or(true, |a| a == b.as_bytes());
        self.slot_id.map_or(true, |id| id == slot)
            && same(&self.slot_manufacturer, &info.manufacturer_id)
            && same(&self.slot_description, &info.slot_description)
    }

    pub fn matches_token(&self, info: &TokenInfo) -> bool {
        let same = |a: &Option<Vec<u8>>, b: &str| a.as_deref().map_or(true, |a| a == b.as_bytes());
        same(&self.token, &info.label)
            && same(&self.serial, &info.serial_number)
            && same(&self.manufacturer, &info.manufacturer_id)
            && same(&self.model, &info.model)
    }
}

/// A fixed-size, blank-padded field of a PKCS #11 structure without its
/// padding (C++ `getString`)
pub fn get_string(field: &[u8]) -> &[u8] {
    match field.iter().rposition(|&c| c != b' ') {
        Some(pos) => &field[..=pos],
        None => &[],
    }
}

fn make_p_str(s: &[u8], out: &mut String) {
    const XDIGITS: &[u8; 16] = b"0123456789ABCDEF";
    for &ch in s {
        if pchar(ch) || ch == b'&' {
            out.push(ch as char);
        } else {
            out.push('%');
            out.push(XDIGITS[(ch >> 4) as usize] as char);
            out.push(XDIGITS[(ch & 0x0f) as usize] as char);
        }
    }
}

/// The URI that names a token (C++ `makeURI`):
/// `pkcs11:token=<label>;manufacturer=<id>;model=<model>;serial=<serial>`
pub fn make_uri(token: &TokenInfo) -> String {
    let mut result = String::from("pkcs11:token=");
    make_p_str(token.label.as_bytes(), &mut result);
    result += ";manufacturer=";
    make_p_str(token.manufacturer_id.as_bytes(), &mut result);
    result += ";model=";
    make_p_str(token.model.as_bytes(), &mut result);
    result += ";serial=";
    make_p_str(token.serial_number.as_bytes(), &mut result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token() -> TokenInfo {
        TokenInfo {
            label: "psibase".into(),
            manufacturer_id: "SoftHSM project".into(),
            model: "SoftHSM v2".into(),
            serial_number: "0123456789abcdef".into(),
        }
    }

    #[test]
    fn make_and_parse() {
        let uri = make_uri(&token());
        assert_eq!(
            uri,
            "pkcs11:token=psibase;manufacturer=SoftHSM%20project;model=SoftHSM%20v2;serial=0123456789abcdef"
        );
        let parsed = Uri::parse(&uri).unwrap();
        assert!(parsed.matches_token(&token()));
        let mut other = token();
        other.serial_number = "x".into();
        assert!(!parsed.matches_token(&other));
        assert!(parsed.matches_library(&LibraryInfo::default()));
        assert!(parsed.matches_slot(7, &SlotInfo::default()));
    }

    #[test]
    fn attributes() {
        let u = Uri::parse(
            "pkcs11:library-version=2.40;slot-id=5;id=%01%ff;object=my%20key;type=private?module-path=/usr/lib/x.so&pin-value=12%2634",
        )
        .unwrap();
        assert_eq!(
            u.library_version,
            Some(Version {
                major: 2,
                minor: 40
            })
        );
        assert_eq!(u.slot_id, Some(5));
        assert_eq!(u.id.as_deref(), Some(&[1u8, 0xff][..]));
        assert_eq!(u.object.as_deref(), Some(&b"my key"[..]));
        assert_eq!(u.type_, Some(ObjectClass::PrivateKey));
        assert_eq!(u.module_path.as_deref(), Some(&b"/usr/lib/x.so"[..]));
        assert_eq!(u.pin_value.as_deref(), Some(&b"12&34"[..]));
        assert!(u.matches_slot(5, &SlotInfo::default()));
        assert!(!u.matches_slot(6, &SlotInfo::default()));
        assert_eq!(Uri::parse("pkcs11:").unwrap(), Uri::default());
        assert_eq!(Uri::parse("pkcs11:?").unwrap(), Uri::default());
        assert_eq!(
            Uri::parse("pkcs11:library-version=3")
                .unwrap()
                .library_version,
            Some(Version { major: 3, minor: 0 })
        );
    }

    #[test]
    fn errors_have_the_cpp_text() {
        let e = |s: &str| Uri::parse(s).unwrap_err().to_string();
        assert_eq!(
            e("foo"),
            "Invalid PKCS #11 URI, expected 'pkcs11:...', got: 'foo'"
        );
        assert_eq!(e("pkcs11:token=a;token=b"), "Duplicate token attribute");
        assert_eq!(e("pkcs11:bogus=1"), "Unknown attribute: bogus");
        assert_eq!(e("pkcs11:bogus"), "Expected attribute");
        assert_eq!(e("pkcs11:token=a b"), "Expected end of URI");
        assert_eq!(e("pkcs11:token=%zz"), "Expected hex digit");
        assert_eq!(e("pkcs11:type=key"), "invalid type");
        assert_eq!(e("pkcs11:slot-id=x"), "Expected integer");
        assert_eq!(e("pkcs11:library-version=256"), "Expected integer");
        assert_eq!(
            e("pkcs11:?pin-source=file"),
            "Unknown attribute: pin-source"
        );
        // As the C++ has it: see parse_p_attr.
        assert!(Uri::parse("pkcs11:library-manufacturer=a;library-manufacturer=b").is_ok());
        assert_eq!(
            e("pkcs11:library-description=a;library-manufacturer=b"),
            "Duplicate library-manufacturer attribute"
        );
    }

    #[test]
    fn padding() {
        assert_eq!(get_string(b"abc   "), b"abc");
        assert_eq!(get_string(b"      "), b"");
        assert_eq!(get_string(b" a b"), b" a b");
    }
}
