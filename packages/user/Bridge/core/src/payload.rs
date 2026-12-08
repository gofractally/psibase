//! The payload of a relay message between two `bridge` services: the pssz
//! encoding of [`BridgePayload`], declared as `doc/src/services/bridge.md`
//! declares it, member by member, with its names.
#![allow(non_snake_case)]

/// A token, named by where it was created. Closed for good: a chain id
/// and a token number, with no header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
#[psio(definition_will_not_change)]
pub struct TokenRef {
    pub home: [u8; 32],
    pub token: u32,
}

/// A home token is on its way to a foreign chain. `precision` and
/// `max_issued` travel every time: the first `Lock` of a token creates its
/// wrapped form, and no message depends on an earlier one having arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
#[pssz(max_dynamic_data = 255)]
pub struct Lock {
    pub token: TokenRef,
    pub precision: u8,
    pub maxIssued: u64,
    pub amount: u64,
    /// An account's number (`AccountNumber` on the wire).
    pub receiver: u64,
    /// THE LANE (see `Lane`): the channel on the token's home chain that
    /// a `Return` must be proven on, and the channel on the foreign chain
    /// that a `Lock` must be proven on. Absent: the one that chain's
    /// producers endorsed.
    pub homeChannel: Option<[u8; 32]>,
    pub foreignChannel: Option<[u8; 32]>,
}

/// A wrapped token is on its way home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
#[pssz(max_dynamic_data = 255)]
pub struct Return {
    pub token: TokenRef,
    pub amount: u64,
    pub receiver: u64,
    /// The lane of the wrapped token that was burned, as its `Lock`s had it.
    pub homeChannel: Option<[u8; 32]>,
    pub foreignChannel: Option<[u8; 32]>,
}

/// A new message is a new alternative appended at the end. A bridge that
/// does not know it fails the delivery, which can be made again after an
/// upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub enum BridgePayload {
    Lock(Lock),
    Return(Return),
}

/// The relay's limit for a payload.
pub const MAX_PAYLOAD: usize = 1024;

/// The validated write: the bytes leave the service.
pub fn pack(payload: &BridgePayload) -> Option<Vec<u8>> {
    psio::try_to_pssz(payload).ok().filter(|bytes| bytes.len() <= MAX_PAYLOAD)
}

/// The checked read: nothing from another chain is read unvalidated.
pub fn unpack(bytes: &[u8]) -> Option<BridgePayload> {
    if bytes.len() > MAX_PAYLOAD {
        return None;
    }
    psio::from_pssz::<BridgePayload>(bytes).ok()
}
