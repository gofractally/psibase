//! A Git key belongs to one account on one chain. It is independent of
//! account authorization, wallet paths and app keys. Keep in sync with
//! packages/user/Vault/ui/src/git-sign/ssh.ts. Only complete, ordinary
//! Git objects can be signed, in OpenSSH's fixed 'git' namespace.
use crate::method;
use base64::{engine::general_purpose::STANDARD, Engine};
use hmac::{Hmac, Mac};
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use psio::{PsszPack, PsszUnpack};
use sha2::{Digest, Sha256, Sha512};

const ALGORITHM: &str = "ecdsa-sha2-nistp256";
pub const MAX_PAYLOAD: usize = 1024 * 1024;
const INVALID: &str = "Expected a complete unsigned Git commit or annotated tag.";

#[derive(Default, PsszPack, PsszUnpack)]
pub struct Input {
    pub chain: [u8; 32],
    pub expected: String,
    pub repository: String,
    pub payload: Vec<u8>,
}

fn object_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64)
        && text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn identity(text: &str) -> bool {
    let mut parts = text.rsplitn(3, ' ');
    let zone = parts.next().unwrap_or_default();
    let epoch = parts.next().unwrap_or_default();
    let Some((name, email)) = parts.next().unwrap_or_default().split_once(" <") else {
        return false;
    };
    zone.len() == 5
        && zone.starts_with(['+', '-'])
        && zone[1..].bytes().all(|b| b.is_ascii_digit())
        && !epoch.is_empty()
        && epoch.bytes().all(|b| b.is_ascii_digit())
        && !name.is_empty()
        && !name.contains(['<', '>'])
        && email.ends_with('>')
        && email.len() > 1
        && !email[..email.len() - 1].contains(['<', '>', ' '])
}
fn tag_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.ends_with('.')
        && !name.contains("..")
        && !name.contains("@{")
        && !name.contains([' ', '~', '^', ':', '?', '*', '[', '\\'])
        && name
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock"))
}

/// Validate before asking the person and again in the Vault. The message
/// is literal UTF-8. Exclude terminal controls, directional overrides and
/// existing signatures. Unknown, folded or duplicate headers fail closed.
pub fn checked<'a>(method: &str, asked: &'a Input) -> Result<&'a str, String> {
    let repo = &asked.repository;
    if repo.is_empty()
        || repo.len() > 256
        || repo.split('/').any(|p| matches!(p, "" | "." | ".."))
        || !repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
        || asked.payload.len() > MAX_PAYLOAD
        || asked.expected.len() > 256
    {
        return Err("Invalid Git repository, public key or object size.".into());
    }
    let text = std::str::from_utf8(&asked.payload).map_err(|_| INVALID)?;
    let (header, message) = text.split_once("\n\n").ok_or(INVALID)?;
    if !text.ends_with('\n') || text.chars().any(|c| (c.is_control() && c!='\n' && c!='\t') ||
        matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}'))
        || header.contains('\t') || message.lines().any(|line| line.starts_with("-----BEGIN ") && line.contains("SIGNATURE-----")) {
        return Err(INVALID.into());
    }
    let mut lines = header.lines().peekable();
    match method {
        method::GIT_SIGN_COMMIT => {
            let tree = lines
                .next()
                .and_then(|l| l.strip_prefix("tree "))
                .filter(|s| object_id(s))
                .ok_or(INVALID)?;
            while lines.peek().is_some_and(|l| l.starts_with("parent ")) {
                let parent = &lines.next().unwrap()[7..];
                if !object_id(parent) || parent.len() != tree.len() {
                    return Err(INVALID.into());
                }
            }
            lines
                .next()
                .and_then(|l| l.strip_prefix("author "))
                .filter(|s| identity(s))
                .ok_or(INVALID)?;
            lines
                .next()
                .and_then(|l| l.strip_prefix("committer "))
                .filter(|s| identity(s))
                .ok_or(INVALID)?;
        }
        method::GIT_SIGN_TAG => {
            lines
                .next()
                .and_then(|l| l.strip_prefix("object "))
                .filter(|s| object_id(s))
                .ok_or(INVALID)?;
            if !matches!(
                lines.next(),
                Some("type commit" | "type tree" | "type blob" | "type tag")
            ) {
                return Err(INVALID.into());
            }
            lines
                .next()
                .and_then(|l| l.strip_prefix("tag "))
                .filter(|s| tag_name(s))
                .ok_or(INVALID)?;
            lines
                .next()
                .and_then(|l| l.strip_prefix("tagger "))
                .filter(|s| identity(s))
                .ok_or(INVALID)?;
        }
        _ => return Err(INVALID.into()),
    }
    if lines.next().is_some() {
        return Err(INVALID.into());
    }
    Ok(text)
}

fn git_key(secret: &[u8; 32], chain: &[u8; 32], account: u64) -> Result<SigningKey, String> {
    for counter in 0u8..=255 {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("32 byte key");
        mac.update(b"psibase/vault/git-ssh/p256/v1\0");
        mac.update(chain);
        mac.update(&account.to_le_bytes());
        mac.update(&[counter]);
        let mut bytes = mac.finalize().into_bytes();
        let key = SigningKey::from_bytes(&bytes);
        bytes.fill(0);
        if let Ok(k) = key {
            return Ok(k);
        }
    }
    Err("Git key unavailable.".into())
}
fn field(bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32).to_be_bytes()[..], bytes].concat()
}
fn mpint(bytes: &[u8]) -> Vec<u8> {
    let n = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len());
    let mut out = Vec::new();
    if n < bytes.len() && bytes[n] >= 128 {
        out.push(0);
    }
    out.extend_from_slice(&bytes[n..]);
    field(&out)
}

pub(crate) fn answer(
    secret: &[u8; 32],
    account: u64,
    method: &str,
    asked: &Input,
) -> Result<String, String> {
    let key = git_key(secret, &asked.chain, account)?;
    let point = key.verifying_key().to_encoded_point(false);
    let public = [
        field(ALGORITHM.as_bytes()),
        field(b"nistp256"),
        field(point.as_bytes()),
    ]
    .concat();
    let label = format!("{ALGORITHM} {}", STANDARD.encode(&public));
    if method == method::GIT_PUBLIC_KEY {
        return if asked.payload.is_empty()
            && asked.expected.is_empty()
            && asked.repository.is_empty()
        {
            Ok(label)
        } else {
            Err(INVALID.into())
        };
    }
    if asked.expected != label {
        return Err("Git public key does not match this account.".into());
    }
    checked(method, asked)?;
    // PROTOCOL.sshsig v1. The key, namespace and hash suite are fixed.
    let meta = [field(b"git"), field(&[]), field(b"sha512")].concat();
    let mut signed = b"SSHSIG".to_vec();
    signed.extend_from_slice(&meta);
    signed.extend(field(&Sha512::digest(&asked.payload)));
    let sig: Signature = key.try_sign(&signed).map_err(|_| "Git signing failed.")?;
    let bytes = sig.normalize_s().unwrap_or(sig).to_bytes();
    let inner = [mpint(&bytes[..32]), mpint(&bytes[32..])].concat();
    let sigblob = [field(ALGORITHM.as_bytes()), field(&inner)].concat();
    let mut encoded = b"SSHSIG".to_vec();
    encoded.extend_from_slice(&1u32.to_be_bytes());
    encoded.extend(field(&public));
    encoded.extend(meta);
    encoded.extend(field(&sigblob));
    let mut armor = "-----BEGIN SSH SIGNATURE-----\n".to_string();
    for line in STANDARD.encode(encoded).as_bytes().chunks(70) {
        armor.push_str(std::str::from_utf8(line).unwrap());
        armor.push('\n');
    }
    armor.push_str("-----END SSH SIGNATURE-----\n");
    Ok(armor)
}
