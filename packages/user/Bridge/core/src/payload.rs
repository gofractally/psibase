//! The payload of a relay message between two `bridge` services: the pssz
//! encoding of [`BridgePayload`], declared as `doc/src/services/bridge.md`
//! declares it, member by member, with its names.
#![allow(non_snake_case)]

/// A token, named by where it was created. Closed for good: a chain id
/// and a token number, with no header.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct TokenRef {
    pub home: [u8; 32],
    pub token: u32,
}

/// A home token is on its way to a foreign chain. `precision` and
/// `max_issued` travel every time: the first `Lock` of a token creates its
/// wrapped form, and no message depends on an earlier one having arrived.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 255)]
pub struct Lock {
    pub token: TokenRef,
    pub precision: u8,
    pub maxIssued: u64,
    pub amount: u64,
    /// An account's number (`AccountNumber` on the wire).
    pub receiver: u64,
    /// WHAT THE TOKEN IS CALLED ON ITS HOME CHAIN, as the sending bridge
    /// service itself read it there (never the sender's word): its
    /// registered symbol in capitals, else its issuer's name for it; 1 to
    /// 6 bytes (`A`-`Z`, `0`-`9`, first a letter), padded with zero bytes.
    /// All zero: it has no such name. See [`name_bytes`], [`name_text`].
    pub name: [u8; 6],
    /// The token's issuer on its home chain (an account's number), read
    /// the same way. It travels every time, as the name does.
    pub issuer: u64,
    /// WHO SENT IT, on the chain it came from: who is given the amount
    /// back if the message is not received in time and voided. Set on
    /// every message.
    pub sender: Option<u64>,
}

/// No name: a `Lock` of a token that has none.
pub const NO_NAME: [u8; 6] = [0; 6];

/// Whether a text is a token's name: 1 to 6 bytes, `A`-`Z` and `0`-`9`,
/// first a letter (the token ledger's rule for an issuer's name).
pub fn is_name(text: &str) -> bool {
    let bytes = text.as_bytes();
    (1..=6).contains(&bytes.len())
        && bytes[0].is_ascii_uppercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// A name as a `Lock` carries it; [`NO_NAME`] for what is no name.
pub fn name_bytes(text: &str) -> [u8; 6] {
    let mut bytes = NO_NAME;
    if is_name(text) {
        bytes[..text.len()].copy_from_slice(text.as_bytes());
    }
    bytes
}

/// The name a `Lock` carries, if it carries one: what is not a name
/// (bytes after a zero, anything outside the rule) is none.
pub fn name_text(bytes: &[u8; 6]) -> Option<String> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(6);
    if bytes[end..].iter().any(|b| *b != 0) {
        return None;
    }
    let text = std::str::from_utf8(&bytes[..end]).ok()?;
    is_name(text).then(|| text.to_string())
}

/// A wrapped token is on its way home.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 255)]
pub struct Return {
    pub token: TokenRef,
    pub amount: u64,
    pub receiver: u64,
    /// As in `Lock`.
    pub sender: Option<u64>,
}

/// A new message is a new alternative appended at the end. A bridge that
/// does not know it fails the delivery, which can be made again after an
/// upgrade.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum BridgePayload {
    Lock(Lock),
    Return(Return),
}

/// How many alternatives this version knows: the first byte of a payload
/// is its alternative's number.
pub const ALTERNATIVES: u8 = 2;

/// The validated write: the bytes leave the service.
pub fn pack(payload: &BridgePayload) -> Option<Vec<u8>> {
    psio::try_to_pssz(payload).ok()
}

/// The checked read: nothing from another chain is read unvalidated.
pub fn unpack(bytes: &[u8]) -> Option<BridgePayload> {
    psio::from_pssz::<BridgePayload>(bytes).ok()
}

/// A NOTICE's body, as relay declares it (`relay_core::Voided`): the
/// number of the voided message among those from its chain to the chain
/// that voided it, and that message's body hash. CLOSED, as relay's is:
/// exactly 40 bytes, the number least significant byte first, then the
/// 32 bytes of the hash, with no size before them.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct Voided {
    pub seq: u64,
    pub bodyHash: [u8; 32],
}

pub fn unpack_voided(bytes: &[u8]) -> Option<Voided> {
    psio::from_pssz::<Voided>(bytes).ok()
}

pub fn pack_voided(voided: &Voided) -> Vec<u8> {
    psio::to_pssz(voided)
}
