//! Sealed payment routes and circular settlements. The query service searches
//! and seals. Execution opens the envelope and never searches.
//!
//! Payment routes always have twelve slots, including unused padding, so the
//! blob does not reveal how many hops were used. Each slot is keyed by the
//! account that must be the current debtor.
//!
//! Each slot also carries the amount that hop must draw, in the hop's asset
//! and after fees. Execution prices every hop live and rejects the payment if
//! any draw differs, so a replaced fee, FX rate or relay reserve fails instead
//! of filling at a worse price inside `min_return`.
//!
//! The key is objective state, so this keeps hops from the UI and plugin. It
//! is not secrecy from anyone who reads the key table or history.
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use hmac::{Hmac, Mac};
use psibase::fracpack::{Pack, Unpack};
use psibase::AccountNumber;
use sha2::Sha256;

use crate::tables::RouteKey;

pub const INVALID: &str = "payment unavailable; request a fresh preview";
pub const SLOTS: usize = 12;
/// Quote lifetime. Execution also rejects a stamp more than five minutes ahead.
pub const QUOTE_TTL: i64 = 60;
const SKEW: i64 = 300;
const PLAIN: usize = 32;
const SEALED: usize = 48;

type HmacSha = Hmac<Sha256>;

#[derive(Clone, Debug)]
pub struct RouteTerms {
    pub epoch: u64,
    pub payer: AccountNumber,
    pub payee: AccountNumber,
    pub from_asset: u16,
    pub to_asset: u16,
    pub amount_in: u64,
    pub amount_out: u64,
    pub expires_at: i64,
}

/// A draw on the next creditor, priced in raw units of the hop's asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuotedHop {
    pub account: AccountNumber,
    pub asset_id: u16,
    pub amount: u64,
}

#[derive(Clone, Debug)]
pub struct OpenedRoute {
    pub terms: RouteTerms,
    pub hops: Vec<QuotedHop>,
}

fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 15) as usize] as char);
    }
    out
}

fn hex_decode(value: &str) -> Result<Vec<u8>, &'static str> {
    if value.len() % 2 != 0 {
        return Err(INVALID);
    }
    fn digit(b: u8) -> Result<u8, &'static str> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(b - b'a' + 10),
            _ => Err(INVALID),
        }
    }
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|c| Ok(digit(c[0])? * 16 + digit(c[1])?))
        .collect()
}

/// A circle is not a payment route. Each account owes the next (last owes
/// first), and the first is the only account that may submit this proposal.
/// Each entry binds a debtor to its full outgoing balance, not just the minimum.
#[derive(psibase::Pack, psibase::Unpack)]
pub struct Settlement {
    pub debts: Vec<(AccountNumber, u64)>,
    pub asset_id: u16,
    pub expires_at: i64,
}

impl Settlement {
    pub const MAX_DEBTS: usize = 256;
    // Maximum padded plaintext bucket plus nonce and authentication tag, in hex.
    const MAX_ENCODED: usize = 2 * (8192 + 24 + 16);
    pub(crate) const INVALID: &str = "settlement unavailable; check for a new match";

    pub fn amount(&self) -> u64 {
        self.debts.iter().map(|&(_, owed)| owed).min().unwrap_or(0)
    }

    // Domain separation from payment routes, including when a rotation
    // reuses the same key material. The epoch is bound by the derived key.
    fn cipher(key: &RouteKey) -> Result<XChaCha20Poly1305, &'static str> {
        if key.secret.len() != 32 {
            return Err(Self::INVALID);
        }
        let mut mac = <HmacSha as Mac>::new_from_slice(&key.secret).map_err(|_| Self::INVALID)?;
        mac.update(b"psibase:tally:settlement:v2\0");
        mac.update(&key.epoch.to_le_bytes());
        Ok(XChaCha20Poly1305::new(&mac.finalize().into_bytes()))
    }

    pub fn seal(&self, key: &RouteKey, nonce: &[u8; 24]) -> Result<String, &'static str> {
        if !(3..=Self::MAX_DEBTS).contains(&self.debts.len()) {
            return Err(Self::INVALID);
        }
        // Bucket lengths rather than disclosing the exact number of debts.
        let mut plain = self.packed();
        plain.push(1);
        let size = plain
            .len()
            .max(256)
            .checked_next_power_of_two()
            .ok_or(Self::INVALID)?;
        plain.resize(size, 0);
        let sealed = Self::cipher(key)?
            .encrypt(XNonce::from_slice(nonce), plain.as_slice())
            .map_err(|_| Self::INVALID)?;
        let mut blob = nonce.to_vec();
        blob.extend_from_slice(&sealed);
        Ok(hex_encode(&blob))
    }

    pub(crate) fn open(key: &RouteKey, encoded: &str, now: i64) -> Result<Self, &'static str> {
        if encoded.len() > Self::MAX_ENCODED {
            return Err(Self::INVALID);
        }
        let blob = hex_decode(encoded).map_err(|_| Self::INVALID)?;
        let (nonce, sealed) = blob.split_at_checked(24).ok_or(Self::INVALID)?;
        let plain = Self::cipher(key)?
            .decrypt(XNonce::from_slice(nonce), sealed)
            .map_err(|_| Self::INVALID)?;
        let end = plain.iter().rposition(|&b| b != 0).ok_or(Self::INVALID)?;
        if plain[end] != 1 {
            return Err(Self::INVALID);
        }
        let proposal = Self::unpacked(&plain[..end]).map_err(|_| Self::INVALID)?;
        let mut seen = std::collections::BTreeSet::new();
        if !(now..=now.saturating_add(QUOTE_TTL)).contains(&proposal.expires_at)
            || !(3..=Self::MAX_DEBTS).contains(&proposal.debts.len())
            || proposal.debts.iter().any(|(a, _)| !seen.insert(a.value))
        {
            return Err(Self::INVALID);
        }
        Ok(proposal)
    }
}

fn context_mac_bytes(terms: &RouteTerms) -> [u8; 53] {
    let mut out = [0_u8; 53];
    out[0] = 1;
    out[1..9].copy_from_slice(&terms.epoch.to_le_bytes());
    out[9..17].copy_from_slice(&terms.payer.value.to_le_bytes());
    out[17..25].copy_from_slice(&terms.payee.value.to_le_bytes());
    out[25..27].copy_from_slice(&terms.from_asset.to_le_bytes());
    out[27..29].copy_from_slice(&terms.to_asset.to_le_bytes());
    out[29..37].copy_from_slice(&terms.amount_in.to_le_bytes());
    out[37..45].copy_from_slice(&terms.amount_out.to_le_bytes());
    out[45..].copy_from_slice(&(terms.expires_at as u64).to_le_bytes());
    out
}

fn parse_context(bytes: &[u8]) -> Result<RouteTerms, &'static str> {
    if bytes.len() != 53 || bytes[0] != 1 {
        return Err(INVALID);
    }
    Ok(RouteTerms {
        epoch: u64::from_le_bytes(bytes[1..9].try_into().unwrap()),
        payer: AccountNumber::new(u64::from_le_bytes(bytes[9..17].try_into().unwrap())),
        payee: AccountNumber::new(u64::from_le_bytes(bytes[17..25].try_into().unwrap())),
        from_asset: u16::from_le_bytes(bytes[25..27].try_into().unwrap()),
        to_asset: u16::from_le_bytes(bytes[27..29].try_into().unwrap()),
        amount_in: u64::from_le_bytes(bytes[29..37].try_into().unwrap()),
        amount_out: u64::from_le_bytes(bytes[37..45].try_into().unwrap()),
        expires_at: i64::from_le_bytes(bytes[45..53].try_into().unwrap()),
    })
}

fn slot_key(
    secret: &[u8],
    terms: &RouteTerms,
    current: AccountNumber,
    index: usize,
) -> Result<[u8; 32], &'static str> {
    if secret.len() != 32 {
        return Err(INVALID);
    }
    let mut mac = <HmacSha as Mac>::new_from_slice(secret).map_err(|_| INVALID)?;
    mac.update(b"psibase:tally:route:v1\0");
    mac.update(&context_mac_bytes(terms));
    mac.update(&current.value.to_le_bytes());
    mac.update(&[index as u8]);
    Ok(mac.finalize().into_bytes().into())
}

fn slot_nonce(base: &[u8; 24], index: usize) -> [u8; 24] {
    let mut n = *base;
    n[23] ^= index as u8;
    n
}

fn outer_mac(
    secret: &[u8],
    terms: &RouteTerms,
    nonce: &[u8],
    layers: &[[u8; SEALED]],
) -> Result<[u8; 32], &'static str> {
    let mut mac = <HmacSha as Mac>::new_from_slice(secret).map_err(|_| INVALID)?;
    mac.update(b"psibase:tally:envelope:v1\0");
    mac.update(&context_mac_bytes(terms));
    mac.update(nonce);
    for layer in layers {
        mac.update(layer);
    }
    Ok(mac.finalize().into_bytes().into())
}

/// Seal each hop with its quoted draw. Randomness covers the nonce and padding.
pub fn seal(
    secret: &[u8],
    terms: RouteTerms,
    hops: &[QuotedHop],
    random: &[u8; 24 + SLOTS * SEALED],
) -> Result<String, &'static str> {
    if hops.is_empty()
        || hops.len() > SLOTS
        || hops[0].amount != terms.amount_in
        || secret.len() != 32
    {
        return Err(INVALID);
    }
    let nonce: [u8; 24] = random[..24].try_into().unwrap();
    let mut layers = [[0_u8; SEALED]; SLOTS];
    let mut current = terms.payer;
    for (index, hop) in hops.iter().enumerate() {
        let mut plain = [0_u8; PLAIN];
        plain[..8].copy_from_slice(&hop.account.value.to_le_bytes());
        plain[8..10].copy_from_slice(&hop.asset_id.to_le_bytes());
        plain[10] = u8::from(index + 1 == hops.len());
        plain[11..19].copy_from_slice(&hop.amount.to_le_bytes());
        plain[19..].copy_from_slice(&random[24 + index * SEALED..24 + index * SEALED + 13]);
        let key = slot_key(secret, &terms, current, index)?;
        let n = slot_nonce(&nonce, index);
        let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| INVALID)?;
        let sealed = cipher
            .encrypt(
                XNonce::from_slice(&n),
                Payload {
                    msg: &plain,
                    aad: b"tally-route-hop-v1",
                },
            )
            .map_err(|_| INVALID)?;
        layers[index].copy_from_slice(&sealed);
        current = hop.account;
    }
    for index in hops.len()..SLOTS {
        layers[index].copy_from_slice(&random[24 + index * SEALED..24 + (index + 1) * SEALED]);
    }
    let tag = outer_mac(secret, &terms, &nonce, &layers)?;
    let mut blob = Vec::with_capacity(53 + 24 + SLOTS * SEALED + 32);
    blob.extend_from_slice(&context_mac_bytes(&terms));
    blob.extend_from_slice(&nonce);
    for layer in &layers {
        blob.extend_from_slice(layer);
    }
    blob.extend_from_slice(&tag);
    Ok(hex_encode(&blob))
}

fn decode(encoded: &str) -> Result<(Vec<u8>, RouteTerms), &'static str> {
    if encoded.len() != 2 * (53 + 24 + SLOTS * SEALED + 32) {
        return Err(INVALID);
    }
    let blob = hex_decode(encoded)?;
    let terms = parse_context(&blob[..53])?;
    Ok((blob, terms))
}

/// Plugin preflight only: read public envelope fields, never the hops. These
/// fields are unauthenticated until `path_pay` opens each route on chain.
/// Check the entire batch before adding any actions to the transaction.
pub fn swap_amounts(
    routes: &[String],
    from_asset: u16,
    to_asset: u16,
    mut amount_in: u64,
    mut min_return: u64,
) -> Result<Vec<(u64, u64)>, &'static str> {
    if from_asset == to_asset || !(1..=crate::split::MAX_LEGS).contains(&routes.len()) {
        return Err(INVALID);
    }
    let mut batch = None;
    let mut amounts = Vec::with_capacity(routes.len());
    for (i, route) in routes.iter().enumerate() {
        let (_, t) = decode(route)?;
        let context = (t.payer, t.epoch, t.expires_at);
        if t.payer != t.payee
            || t.from_asset != from_asset
            || t.to_asset != to_asset
            || t.amount_in == 0
            || t.amount_out == 0
            || batch.is_some_and(|previous| previous != context)
            || routes[..i].contains(route)
        {
            return Err(INVALID);
        }
        batch = Some(context);
        amount_in = amount_in.checked_sub(t.amount_in).ok_or(INVALID)?;
        min_return = min_return.checked_sub(t.amount_out).ok_or(INVALID)?;
        amounts.push((t.amount_in, t.amount_out));
    }
    if amount_in != 0 || min_return != 0 {
        return Err(INVALID);
    }
    Ok(amounts)
}

pub fn open(secret: &[u8], encoded: &str, now: i64) -> Result<OpenedRoute, &'static str> {
    let (blob, terms) = decode(encoded)?;
    if secret.len() != 32 || terms.expires_at < now || terms.expires_at > now + SKEW {
        return Err(INVALID);
    }
    let nonce: [u8; 24] = blob[53..77].try_into().unwrap();
    let mut layers = [[0_u8; SEALED]; SLOTS];
    for (index, layer) in layers.iter_mut().enumerate() {
        let start = 77 + index * SEALED;
        layer.copy_from_slice(&blob[start..start + SEALED]);
    }
    let tag: [u8; 32] = blob[blob.len() - 32..].try_into().unwrap();
    let expect_tag = outer_mac(secret, &terms, &nonce, &layers)?;
    if tag != expect_tag {
        return Err(INVALID);
    }
    let mut hops = Vec::new();
    let mut current = terms.payer;
    for index in 0..SLOTS {
        let key = slot_key(secret, &terms, current, index)?;
        let n = slot_nonce(&nonce, index);
        let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| INVALID)?;
        let plain = cipher
            .decrypt(
                XNonce::from_slice(&n),
                Payload {
                    msg: &layers[index],
                    aad: b"tally-route-hop-v1",
                },
            )
            .map_err(|_| INVALID)?;
        if plain.len() != PLAIN || plain[10] > 1 {
            return Err(INVALID);
        }
        let hop = QuotedHop {
            account: AccountNumber::new(u64::from_le_bytes(plain[..8].try_into().unwrap())),
            asset_id: u16::from_le_bytes(plain[8..10].try_into().unwrap()),
            amount: u64::from_le_bytes(plain[11..19].try_into().unwrap()),
        };
        let end = plain[10] != 0;
        hops.push(hop);
        if end {
            if hop.account != terms.payee || hop.asset_id != terms.to_asset {
                return Err(INVALID);
            }
            if hops[0].asset_id != terms.from_asset || hops[0].amount != terms.amount_in {
                return Err(INVALID);
            }
            return Ok(OpenedRoute { terms, hops });
        }
        current = hop.account;
    }
    Err(INVALID)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [42; 32];
    const NOW: i64 = 1_000;

    fn acct(n: u64) -> AccountNumber {
        AccountNumber::new(n)
    }

    fn hop(account: u64, asset_id: u16, amount: u64) -> QuotedHop {
        QuotedHop {
            account: acct(account),
            asset_id,
            amount,
        }
    }

    fn terms() -> RouteTerms {
        RouteTerms {
            epoch: 1,
            payer: acct(1),
            payee: acct(3),
            from_asset: 7,
            to_asset: 7,
            amount_in: 101,
            amount_out: 100,
            expires_at: NOW + QUOTE_TTL,
        }
    }

    fn random(fill: u8) -> [u8; 24 + SLOTS * SEALED] {
        [fill; 24 + SLOTS * SEALED]
    }

    fn two_hops(fill: u8) -> String {
        seal(
            &KEY,
            terms(),
            &[hop(2, 7, 101), hop(3, 7, 100)],
            &random(fill),
        )
        .unwrap()
    }

    #[test]
    fn roundtrip_returns_the_hops_amounts_and_terms() {
        let opened = open(&KEY, &two_hops(9), NOW).unwrap();
        assert_eq!(opened.hops, [hop(2, 7, 101), hop(3, 7, 100)]);
        assert_eq!(opened.terms.payer, acct(1));
        assert_eq!(opened.terms.amount_in, 101);
        assert_eq!(opened.terms.amount_out, 100);
    }

    #[test]
    fn iou_swap_preflight_binds_self_payment_assets_and_checked_totals() {
        let leg = |payer, payee, amount_in, seed| {
            let terms = RouteTerms {
                payer: acct(payer),
                payee: acct(payee),
                to_asset: 8,
                amount_in,
                ..terms()
            };
            seal(
                &KEY,
                terms,
                &[hop(2, 7, amount_in), hop(payee, 8, 100)],
                &random(seed),
            )
            .unwrap()
        };
        let first = leg(1, 1, 101, 1);
        let second = leg(1, 1, 105, 2);
        let routes = [first.clone(), second.clone()];
        assert_eq!(
            swap_amounts(&routes, 7, 8, 206, 200),
            Ok(vec![(101, 100), (105, 100)])
        );
        assert_eq!(
            swap_amounts(&routes[..1], 7, 8, 101, 100),
            Ok(vec![(101, 100)])
        );
        for (from, to, send, receive) in [
            (8, 7, 206, 200),
            (7, 7, 206, 200),
            (7, 8, 205, 200),
            (7, 8, 206, 199),
            (7, 8, 206, 201),
        ] {
            assert_eq!(swap_amounts(&routes, from, to, send, receive), Err(INVALID));
        }
        for other in [leg(1, 3, 105, 2), leg(3, 3, 105, 2), String::new()] {
            assert_eq!(
                swap_amounts(&[first.clone(), other], 7, 8, 206, 200),
                Err(INVALID)
            );
        }
        assert_eq!(
            swap_amounts(&[first.clone(), first], 7, 8, 202, 200),
            Err(INVALID)
        );
        assert_eq!(
            swap_amounts(&[leg(1, 1, u64::MAX, 3), second], 7, 8, 104, 200),
            Err(INVALID)
        );
        assert_eq!(swap_amounts(&[], 7, 8, 0, 0), Err(INVALID));
        let five: Vec<_> = (1..=5).map(|i| leg(1, 1, 100, i)).collect();
        assert_eq!(swap_amounts(&five, 7, 8, 500, 500), Err(INVALID));
    }

    #[test]
    fn blob_length_does_not_show_the_hop_count() {
        let one = seal(
            &KEY,
            RouteTerms {
                payee: acct(2),
                amount_in: 100,
                ..terms()
            },
            &[hop(2, 7, 100)],
            &random(5),
        )
        .unwrap();
        let three = seal(
            &KEY,
            terms(),
            &[hop(2, 7, 101), hop(4, 7, 100), hop(3, 7, 100)],
            &random(6),
        )
        .unwrap();
        assert_eq!(one.len(), three.len());
        assert_eq!(one.len(), two_hops(1).len());
    }

    #[test]
    fn a_wrong_key_does_not_open() {
        assert!(open(&[43; 32], &two_hops(9), NOW).is_err());
    }

    #[test]
    fn any_flipped_byte_is_rejected() {
        let good = two_hops(9);
        for at in [0, 20, 60, 100, good.len() / 2, good.len() - 2] {
            let mut bytes = good.clone().into_bytes();
            bytes[at] = if bytes[at] == b'0' { b'1' } else { b'0' };
            let bad = String::from_utf8(bytes).unwrap();
            assert!(open(&KEY, &bad, NOW).is_err(), "byte {at} was not covered");
        }
    }

    #[test]
    fn padding_slots_are_covered_by_the_tag() {
        let good = two_hops(9);
        // Slot 11 is unused padding, just before the 32 byte tag.
        let pad = good.len() - 64 - 4;
        let mut bytes = good.into_bytes();
        bytes[pad] = if bytes[pad] == b'0' { b'1' } else { b'0' };
        assert!(open(&KEY, &String::from_utf8(bytes).unwrap(), NOW).is_err());
    }

    #[test]
    fn expiry_window_is_enforced() {
        let route = two_hops(9);
        assert!(open(&KEY, &route, NOW).is_ok());
        assert!(open(&KEY, &route, NOW + QUOTE_TTL).is_ok());
        assert!(open(&KEY, &route, NOW + QUOTE_TTL + 1).is_err());
        // A stamp far in the future is rejected even though it is not expired.
        let far = seal(
            &KEY,
            RouteTerms {
                expires_at: NOW + 10_000,
                ..terms()
            },
            &[hop(2, 7, 101), hop(3, 7, 100)],
            &random(9),
        )
        .unwrap();
        assert!(open(&KEY, &far, NOW).is_err());
    }

    #[test]
    fn a_route_must_end_at_the_payee_in_the_to_asset() {
        let wrong_payee =
            seal(&KEY, terms(), &[hop(2, 7, 101), hop(4, 7, 100)], &random(9)).unwrap();
        assert!(open(&KEY, &wrong_payee, NOW).is_err());
        let wrong_asset =
            seal(&KEY, terms(), &[hop(2, 7, 101), hop(3, 8, 100)], &random(9)).unwrap();
        assert!(open(&KEY, &wrong_asset, NOW).is_err());
    }

    #[test]
    fn the_first_hop_amount_must_be_the_quoted_send() {
        // Sealing refuses a route whose first hop is not the quoted draw.
        assert!(seal(&KEY, terms(), &[hop(2, 7, 99), hop(3, 7, 100)], &random(9),).is_err());
    }

    #[test]
    fn hop_amounts_are_authenticated() {
        // Two routes that differ only in the second hop amount must not
        // share a tag, or one could be swapped for the other.
        let a = two_hops(9);
        let b = seal(&KEY, terms(), &[hop(2, 7, 101), hop(3, 7, 99)], &random(9)).unwrap();
        assert_ne!(a, b);
        assert_eq!(
            open(&KEY, &b, NOW).unwrap().hops,
            [hop(2, 7, 101), hop(3, 7, 99)]
        );
        // Splice the second slot of `b` into `a`: the outer tag must fail.
        let slot = |s: &str, i: usize| {
            s[(53 + 24 + i * SEALED) * 2..(53 + 24 + (i + 1) * SEALED) * 2].to_string()
        };
        let spliced = a.replacen(&slot(&a, 1), &slot(&b, 1), 1);
        assert_ne!(spliced, a);
        assert!(open(&KEY, &spliced, NOW).is_err());
    }

    #[test]
    fn malformed_input_is_rejected() {
        assert!(open(&KEY, "", NOW).is_err());
        assert!(open(&KEY, "zz", NOW).is_err());
        assert!(open(&KEY, &"a".repeat(5000), NOW).is_err());
        assert!(seal(&KEY, terms(), &[], &random(1)).is_err());
        assert!(seal(&KEY, terms(), &[hop(3, 7, 101); SLOTS + 1], &random(1)).is_err());
        assert!(seal(&[1; 31], terms(), &[hop(3, 7, 101)], &random(1)).is_err());
    }
}
