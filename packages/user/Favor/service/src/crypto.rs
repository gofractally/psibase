//! Self-contained, fixed-seven-slot route envelopes. The objective service key
//! is never exported by the app. No query-local state is needed during replay.
//!
//! AN ENVELOPE IS BYTES, always [`ENVELOPE`] of them, whatever the way it
//! seals: its public part (the [`Context`], at fixed places), a nonce,
//! seven sealed layers (the hops of the way, then padding nobody can tell
//! from a hop) and a tag over all of it. The unit is its code and every
//! amount a whole number, the request's name is its 32 bytes and the
//! reference its 16: nothing in it is text.
//!
//! ```text
//!   0  epoch (8)            50  has a request (1: 0 or 1)
//!   8  payer (8)            51  the request's name (32; zeros with none)
//!  16  payee (8)            83  the reference (16)
//!  24  unit (2)             99  nonce (24)
//!  26  amount (8)          123  seven layers (48 each)
//!  34  total (8)           459  tag (32)
//!  42  expires at (8)      491  the end
//! ```
//!
//! Numbers are little-endian. This is the one layout there is: nothing in
//! an envelope says which layout it has. Whatever is not exactly this is
//! refused: another length, a flag that is neither 0 nor 1, a byte that is
//! not zero where zeros belong.
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

pub const INVALID: &str = "Payment unavailable; request a fresh preview";
pub const SLOTS: usize = 7;
/// A reference: 16 bytes, whatever they are.
pub const REFERENCE: usize = 16;
/// A request's name: the SHA-256 of its secret.
pub const HASH: usize = 32;
pub const NONCE: usize = 24;
/// A sealed layer: a hop's 32 bytes and the cipher's 16 of its own.
pub const LAYER: usize = 48;
pub const TAG: usize = 32;
/// The public part, in bytes.
pub const CONTEXT: usize = 83 + REFERENCE;
/// An envelope, in bytes: every one has exactly this many.
pub const ENVELOPE: usize = CONTEXT + NONCE + SLOTS * LAYER + TAG;
/// The randomness one envelope is sealed with: its nonce, and a layer's
/// worth for each slot (padding of a hop, or all of a slot no hop is in).
pub const RANDOM: usize = NONCE + SLOTS * LAYER;

/// What an envelope says in the open: what `pay` is checked against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub epoch: u64,
    /// The two accounts, as their numbers.
    pub payer: u64,
    pub payee: u64,
    /// The unit's code.
    pub unit: u16,
    /// In the unit's smallest steps, as every amount is.
    pub amount: u64,
    pub total: u64,
    pub expires_at: i64,
    /// What makes this record one record: 16 bytes.
    pub reference: [u8; REFERENCE],
    /// The hash of the secret of the request it is recorded against.
    pub request: Option<[u8; HASH]>,
}
impl Context {
    /// The public part as its bytes: every context has this one form.
    pub fn bytes(&self) -> [u8; CONTEXT] {
        let mut out = [0_u8; CONTEXT];
        out[0..8].copy_from_slice(&self.epoch.to_le_bytes());
        out[8..16].copy_from_slice(&self.payer.to_le_bytes());
        out[16..24].copy_from_slice(&self.payee.to_le_bytes());
        out[24..26].copy_from_slice(&self.unit.to_le_bytes());
        out[26..34].copy_from_slice(&self.amount.to_le_bytes());
        out[34..42].copy_from_slice(&self.total.to_le_bytes());
        out[42..50].copy_from_slice(&self.expires_at.to_le_bytes());
        if let Some(hash) = &self.request {
            out[50] = 1;
            out[51..83].copy_from_slice(hash);
        }
        out[83..CONTEXT].copy_from_slice(&self.reference);
        out
    }
    /// Reads exactly what [`Context::bytes`] writes, and nothing else.
    pub fn read(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() != CONTEXT || bytes[50] > 1 {
            return Err(INVALID);
        }
        let number = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let request = if bytes[50] == 1 {
            Some(bytes[51..83].try_into().unwrap())
        } else if bytes[51..83].iter().any(|&b| b != 0) {
            return Err(INVALID);
        } else {
            None
        };
        Ok(Self {
            epoch: number(0),
            payer: number(8),
            payee: number(16),
            unit: u16::from_le_bytes([bytes[24], bytes[25]]),
            amount: number(26),
            total: number(34),
            expires_at: number(42) as i64,
            reference: bytes[83..CONTEXT].try_into().unwrap(),
            request,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    pub context: Context,
    pub nonce: [u8; NONCE],
    pub layers: [[u8; LAYER]; SLOTS],
    pub tag: [u8; TAG],
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hop {
    pub line: u64,
    pub amount: u64,
    pub revision: u64,
    pub end: bool,
}

/// The name of a request, from its secret: the SHA-256 of the secret's
/// 32 bytes. Both are bytes wherever this service has them: it reads
/// neither from text.
pub fn secret_hash(secret: &[u8; HASH]) -> [u8; HASH] {
    Sha256::digest(secret).into()
}
fn key(
    secret: &[u8],
    context: &Context,
    current: u64,
    index: usize,
) -> Result<[u8; 32], &'static str> {
    if secret.len() != 32 {
        return Err(INVALID);
    }
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret).map_err(|_| INVALID)?;
    mac.update(b"psibase:favor:route\0");
    mac.update(&context.bytes());
    mac.update(&current.to_le_bytes());
    mac.update(&[index as u8]);
    Ok(mac.finalize().into_bytes().into())
}
fn nonce(base: &[u8; NONCE], index: usize) -> [u8; NONCE] {
    let mut n = *base;
    n[NONCE - 1] ^= index as u8;
    n
}
impl Envelope {
    /// `random` comes from getRandom in a subjective query, never execution.
    /// `hops`: each with the number of the account it leaves from.
    pub fn seal(
        secret: &[u8],
        context: Context,
        hops: &[(u64, Hop)],
        random: &[u8; RANDOM],
    ) -> Result<Vec<u8>, &'static str> {
        if hops.is_empty() || hops.len() > SLOTS {
            return Err(INVALID);
        }
        let mut envelope = Self {
            context,
            nonce: random[..NONCE].try_into().unwrap(),
            layers: [[0; LAYER]; SLOTS],
            tag: [0; TAG],
        };
        for index in 0..SLOTS {
            let slot = &random[NONCE + index * LAYER..NONCE + (index + 1) * LAYER];
            if let Some((current, hop)) = hops.get(index) {
                let mut bytes = [0_u8; 32];
                bytes[..8].copy_from_slice(&hop.line.to_le_bytes());
                bytes[8..16].copy_from_slice(&hop.amount.to_le_bytes());
                bytes[16..24].copy_from_slice(&hop.revision.to_le_bytes());
                bytes[24] = u8::from(hop.end);
                // Remaining bytes are random padding, not route metadata.
                bytes[25..].copy_from_slice(&slot[..7]);
                let k = key(secret, &envelope.context, *current, index)?;
                let n = nonce(&envelope.nonce, index);
                let cipher = XChaCha20Poly1305::new_from_slice(&k).map_err(|_| INVALID)?;
                let sealed = cipher
                    .encrypt(
                        XNonce::from_slice(&n),
                        Payload {
                            msg: &bytes,
                            aad: b"favor-route-hop",
                        },
                    )
                    .map_err(|_| INVALID)?;
                envelope.layers[index] = sealed.as_slice().try_into().map_err(|_| INVALID)?;
            } else {
                envelope.layers[index].copy_from_slice(slot);
            }
        }
        envelope.tag = envelope.mac(secret)?.finalize().into_bytes().into();
        Ok(envelope.bytes())
    }
    /// The envelope as its [`ENVELOPE`] bytes.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(ENVELOPE);
        out.extend_from_slice(&self.context.bytes());
        out.extend_from_slice(&self.nonce);
        for layer in &self.layers {
            out.extend_from_slice(layer);
        }
        out.extend_from_slice(&self.tag);
        out
    }
    pub fn parse(encoded: &[u8]) -> Result<Self, &'static str> {
        if encoded.len() != ENVELOPE {
            return Err(INVALID);
        }
        let (context, rest) = encoded.split_at(CONTEXT);
        let (nonce, rest) = rest.split_at(NONCE);
        let (sealed, tag) = rest.split_at(SLOTS * LAYER);
        let mut layers = [[0_u8; LAYER]; SLOTS];
        for (layer, bytes) in layers.iter_mut().zip(sealed.chunks_exact(LAYER)) {
            layer.copy_from_slice(bytes);
        }
        Ok(Self {
            context: Context::read(context)?,
            nonce: nonce.try_into().unwrap(),
            layers,
            tag: tag.try_into().unwrap(),
        })
    }
    fn mac(&self, secret: &[u8]) -> Result<Hmac<Sha256>, &'static str> {
        if secret.len() != 32 {
            return Err(INVALID);
        }
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret).map_err(|_| INVALID)?;
        mac.update(b"psibase:favor:envelope\0");
        mac.update(&self.context.bytes());
        mac.update(&self.nonce);
        for layer in &self.layers {
            mac.update(layer);
        }
        Ok(mac)
    }
    pub fn authenticate(&self, secret: &[u8]) -> Result<(), &'static str> {
        self.mac(secret)?
            .verify_slice(&self.tag)
            .map_err(|_| INVALID)
    }
    /// The hop of slot `index`, for the account (`current`, its number) it leaves from.
    pub fn open(&self, secret: &[u8], current: u64, index: usize) -> Result<Hop, &'static str> {
        let k = key(secret, &self.context, current, index)?;
        let n = nonce(&self.nonce, index);
        let cipher = XChaCha20Poly1305::new_from_slice(&k).map_err(|_| INVALID)?;
        let bytes = cipher
            .decrypt(
                XNonce::from_slice(&n),
                Payload {
                    msg: self.layers.get(index).ok_or(INVALID)?,
                    aad: b"favor-route-hop",
                },
            )
            .map_err(|_| INVALID)?;
        if bytes.len() != 32 || bytes[24] > 1 {
            return Err(INVALID);
        }
        Ok(Hop {
            line: u64::from_le_bytes(bytes[..8].try_into().unwrap()),
            amount: u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
            revision: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
            end: bytes[24] != 0,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const ALICE: u64 = 1;
    const BOB: u64 = 2;
    const CAROL: u64 = 3;
    fn context() -> Context {
        Context {
            epoch: 1,
            payer: ALICE,
            payee: CAROL,
            unit: 840,
            amount: 100,
            total: 101,
            expires_at: 123,
            reference: *b"unique-reference",
            request: None,
        }
    }
    fn sample() -> Vec<u8> {
        Envelope::seal(
            &[42; 32],
            context(),
            &[
                (
                    ALICE,
                    Hop {
                        line: 20,
                        amount: 101,
                        revision: 1,
                        end: false,
                    },
                ),
                (
                    BOB,
                    Hop {
                        line: 21,
                        amount: 100,
                        revision: 2,
                        end: true,
                    },
                ),
            ],
            &[17; RANDOM],
        )
        .unwrap()
    }
    #[test]
    fn roundtrip_and_resolution() {
        let route = Envelope::parse(&sample()).unwrap();
        route.authenticate(&[42; 32]).unwrap();
        assert_eq!(route.context, context());
        assert_eq!(route.bytes(), sample());
        assert_eq!(route.open(&[42; 32], BOB, 1).unwrap().line, 21);
        assert!(route.open(&[42; 32], ALICE, 1).is_err());
        assert!(route.open(&[43; 32], BOB, 1).is_err());
    }
    #[test]
    fn an_envelope_is_bytes_of_one_length_with_the_unit_and_whole_numbers() {
        // 83 bytes of what it says of the favor and 16 of reference; then
        // the nonce (24), seven layers (48 each) and the tag (32).
        assert_eq!((CONTEXT, ENVELOPE, RANDOM), (99, 491, 360));
        assert_eq!(ENVELOPE, 83 + 16 + 24 + 7 * 48 + 32);
        let bytes = sample();
        assert_eq!(bytes.len(), ENVELOPE);
        // It begins with what it says of the favor: no byte before that
        // says which layout this is, there being one.
        assert_eq!(bytes[0..8], 1u64.to_le_bytes());
        assert_eq!(bytes[24..26], 840u16.to_le_bytes());
        assert_eq!(bytes[26..34], 100u64.to_le_bytes());
        assert_eq!(bytes[34..42], 101u64.to_le_bytes());
        // The reference is its 16 bytes, where the public part ends; the
        // nonce follows at once.
        assert_eq!(bytes[83..99], *b"unique-reference");
        assert_eq!(bytes[99..123], [17; NONCE]);
        // With a request, and with every byte of the reference and the
        // largest numbers: the same length, and read back as written.
        let full = Context {
            epoch: u64::MAX,
            payer: u64::MAX,
            payee: u64::MAX - 1,
            unit: u16::MAX,
            amount: u64::MAX,
            total: u64::MAX,
            expires_at: i64::MIN,
            reference: [0xff; REFERENCE],
            request: Some([0xab; HASH]),
            ..context()
        };
        assert_eq!(
            Context::read(&full.bytes()).unwrap(),
            full,
            "every field at its largest"
        );
        let sealed = Envelope::seal(
            &[42; 32],
            full.clone(),
            &[(
                u64::MAX,
                Hop {
                    line: u64::MAX,
                    amount: u64::MAX,
                    revision: u64::MAX,
                    end: true,
                },
            )],
            &[9; RANDOM],
        )
        .unwrap();
        assert_eq!(sealed.len(), ENVELOPE);
        let read = Envelope::parse(&sealed).unwrap();
        assert_eq!(read.context, full);
        assert_eq!(read.open(&[42; 32], u64::MAX, 0).unwrap().amount, u64::MAX);
        // A request whose hash is all zeros is still a request.
        let zeros = Context {
            request: Some([0; HASH]),
            ..context()
        };
        assert_eq!(Context::read(&zeros.bytes()).unwrap(), zeros);
        // Any 16 bytes are a reference: all zeros too, and bytes that are
        // no text.
        for reference in [[0; REFERENCE], [0x80; REFERENCE]] {
            let any = Context {
                reference,
                ..context()
            };
            assert_eq!(Context::read(&any.bytes()).unwrap(), any);
        }
    }
    #[test]
    fn all_public_fields_authenticated() {
        let e = Envelope::parse(&sample()).unwrap();
        let mut variants = vec![];
        macro_rules! change {
            ($field:ident,$value:expr) => {{
                let mut m = e.clone();
                m.context.$field = $value;
                variants.push(m);
            }};
        }
        change!(payer, 9);
        change!(payee, 9);
        change!(unit, 1000);
        change!(amount, 99);
        change!(total, 99);
        change!(expires_at, 124);
        change!(reference, *b"reused-reference");
        change!(epoch, 2);
        change!(request, Some([7; HASH]));
        for m in variants {
            assert!(m.authenticate(&[42; 32]).is_err());
            assert!(m.open(&[42; 32], ALICE, 0).is_err());
        }
    }
    #[test]
    fn ciphertext_and_layer_order_authenticated() {
        let mut e = Envelope::parse(&sample()).unwrap();
        e.layers.swap(0, 1);
        assert!(e.open(&[42; 32], ALICE, 0).is_err());
        let mut e = Envelope::parse(&sample()).unwrap();
        e.layers[0][0] ^= 0xff;
        assert!(e.open(&[42; 32], ALICE, 0).is_err());
    }
    #[test]
    fn route_length_is_padded() {
        let one = Envelope::seal(
            &[42; 32],
            context(),
            &[(
                ALICE,
                Hop {
                    line: 20,
                    amount: 101,
                    revision: 1,
                    end: true,
                },
            )],
            &[18; RANDOM],
        )
        .unwrap();
        assert_eq!(one.len(), sample().len());
        assert_ne!(one, sample());
    }
    #[test]
    fn unused_padding_is_authenticated() {
        let mut e = Envelope::parse(&sample()).unwrap();
        e.layers[6][0] ^= 0xff;
        assert!(e.authenticate(&[42; 32]).is_err());
    }
    #[test]
    fn every_byte_of_an_envelope_is_authenticated_or_refused() {
        // Whatever one byte is changed: the bytes are refused as no
        // envelope, or the tag no longer fits.
        let good = sample();
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 1;
            let accepted = Envelope::parse(&bad).is_ok_and(|e| e.authenticate(&[42; 32]).is_ok());
            assert!(!accepted, "byte {at}");
        }
    }
    #[test]
    fn malformed_input_and_other_lengths_rejected() {
        let good = sample();
        assert!(Envelope::parse(&[]).is_err());
        assert!(Envelope::parse(&good[..ENVELOPE - 1]).is_err());
        let mut long = good.clone();
        long.push(0);
        assert!(Envelope::parse(&long).is_err());
        // Zeros of the one length are read (every field has a zero), and
        // are sealed by nobody.
        assert!(Envelope::parse(&vec![0; ENVELOPE])
            .is_ok_and(|zeros| zeros.authenticate(&[42; 32]).is_err()));
        // A flag that is neither 0 nor 1; a name with no request. (A
        // reference has no form to be out of: a changed byte of it is
        // another reference, which the tag does not fit.)
        for (at, value) in [(50, 2), (51, 1), (82, 1)] {
            let mut bad = good.clone();
            bad[at] = value;
            assert!(Envelope::parse(&bad).is_err(), "byte {at} = {value}");
        }
        for at in [83, 98] {
            let mut other = good.clone();
            other[at] ^= 0xff;
            let read = Envelope::parse(&other).unwrap();
            assert_ne!(read.context.reference, context().reference);
            assert!(read.authenticate(&[42; 32]).is_err(), "byte {at}");
        }
        // The length an envelope had while its reference was text is none.
        assert!(Envelope::parse(&[0; 540]).is_err());
    }
    #[test]
    fn a_request_is_named_by_the_sha256_of_its_secrets_bytes() {
        // SHA-256 of thirty-two bytes of 7: the bytes themselves are
        // hashed, not any text of them.
        let name = secret_hash(&[7; HASH]);
        assert_eq!(name[..4], [0x4b, 0xb0, 0x6f, 0x8e]);
        assert_ne!(name, secret_hash(&[8; HASH]));
        assert_ne!(name, [7; HASH]);
    }
}
