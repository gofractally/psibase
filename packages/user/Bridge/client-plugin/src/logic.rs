//! What the bridge's client plugin decides and builds, with nothing of the
//! client in it: which actions a command is (service, method, packed
//! arguments), in which order and in how many transactions, what is
//! refused before anything is signed, and how a message from another
//! chain is read.
//!
//! The service's chain tests include this file by its path
//! (`service/src/tests.rs`) and push exactly these lists, so what the
//! plugin sends is what was tested against the real token service.

use bridge_core::payload::{self, BridgePayload};
use bridge_core::{Error, KIND_DEPOSIT};
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::{AccountNumber, Checksum256, Memo, ServiceWrapper};

pub const BRIDGE: &str = "bridge";
pub const TOKENS: &str = "tokens";

/// The memos of the user's own transfers into and out of the deposit.
pub mod memo {
    pub const TO_SEND: &str = "to send to another chain";
    pub const RECEIVED: &str = "received from another chain";
}

/// An action of a transaction: the sender is the signed-in account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    pub service: String,
    pub method: String,
    pub data: Vec<u8>,
}

fn of_tokens(action: psibase::Action) -> Act {
    Act { service: TOKENS.to_string(), method: action.method.to_string(), data: action.rawData }
}

fn of_bridge(method: &str, data: Vec<u8>) -> Act {
    Act { service: BRIDGE.to_string(), method: method.to_string(), data }
}

fn memo_of(text: &str) -> Memo {
    Memo::new(text.to_string()).expect("the bridge's memos are short")
}

/// `{bridge, user, 16}`: what the bridge holds for an account.
pub fn deposit(user: AccountNumber) -> Address {
    Address { trustee: AccountNumber::from_exact(BRIDGE).expect("bridge is an account's name"), beneficiary: user, kind: KIND_DEPOSIT, tag: String::new() }
}

/// `bridge.open(token)`: once for a token of this chain, before its first deposit.
pub fn open(token: u32) -> Act {
    of_bridge("open", psio::to_pssz(&(token,)))
}

/// `tokens.transfer`: out of the user's balance into their deposit.
pub fn into_deposit(user: AccountNumber, token: u32, units: u64) -> Act {
    of_tokens(Tokens::pack().transfer(token, Address::own(user), deposit(user), Quantity::new(units), memo_of(memo::TO_SEND), vec![], 0, 0))
}

/// `bridge.send(token, amount, toChain, receiver, days)`.
pub fn bridge_send(token: u32, units: u64, to_chain: &[u8; 32], receiver: AccountNumber, days: u16) -> Act {
    let to_chain: Checksum256 = *to_chain;
    of_bridge("send", psio::to_pssz(&(token, Quantity::new(units), to_chain, receiver, days)))
}

/// `tokens.accept(token)`: the user holds a balance of the token from now on.
pub fn accept(token: u32) -> Act {
    of_tokens(Tokens::pack().accept(token))
}

/// `tokens.transfer`: out of the user's deposit into their balance.
pub fn out_of_deposit(user: AccountNumber, token: u32, units: u64) -> Act {
    of_tokens(Tokens::pack().transfer(token, deposit(user), Address::own(user), Quantity::new(units), memo_of(memo::RECEIVED), vec![], 0, 0))
}

/// SEND: one transaction. `opened`: deposits of the token are open at the
/// bridge already (it was sent before, or it is a wrapped token); where
/// they are not, `open` goes first.
pub fn send_actions(user: AccountNumber, token: u32, units: u64, to_chain: &[u8; 32], receiver: AccountNumber, days: u16, opened: bool) -> Vec<Act> {
    let mut actions = Vec::new();
    if !opened {
        actions.push(open(token));
    }
    actions.push(into_deposit(user, token, units));
    actions.push(bridge_send(token, units, to_chain, receiver, days));
    actions
}

/// TAKE: out of the deposit into the balance, which takes a token only
/// once its account accepted it (accepting again changes nothing).
pub fn take_actions(user: AccountNumber, token: u32, units: u64) -> Vec<Act> {
    vec![accept(token), out_of_deposit(user, token, units)]
}

/// How a transfer that is ready is received.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receiving {
    /// Somebody else's: the delivery alone. It waits in its receiver's deposit.
    ForAnother,
    /// The signed-in account's, of a token that is here: ONE transaction,
    /// the delivery and into the balance.
    One { token: u32 },
    /// The signed-in account's, and the first arrival of its token: the
    /// wrapped token has no number until the delivery made it, and a
    /// balance takes a token only by its number. TWO transactions: the
    /// delivery alone, then into the balance.
    FirstArrival,
}

/// `mine`: the signed-in account is the receiver. `token`: the token
/// here, if there is one yet.
pub fn receiving(mine: bool, token: Option<u32>) -> Receiving {
    match (mine, token) {
        (false, _) => Receiving::ForAnother,
        (true, Some(token)) => Receiving::One { token },
        (true, None) => Receiving::FirstArrival,
    }
}

/// The first (or only) transaction of a receive: what the carrier
/// answered as ready, then, with `take`, into `(user, token, units)`'s
/// balance.
pub fn receive_actions(carried: &[Act], take: Option<(AccountNumber, u32, u64)>) -> Vec<Act> {
    let mut actions = carried.to_vec();
    if let Some((user, token, units)) = take {
        actions.extend(take_actions(user, token, units));
    }
    actions
}

/// What is known of a send before it is signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sending {
    pub units: u64,
    /// This chain's id, and the chain the transfer is for.
    pub here: [u8; 32],
    pub to_chain: [u8; 32],
    /// The receiver's account number; 0: none was named.
    pub receiver: u64,
    pub days: u16,
    /// The home chain of the token, if it is a wrapped token.
    pub home: Option<[u8; 32]>,
    /// What a token of this chain's issuer gave up.
    pub unrecallable: bool,
    pub uncancellable: bool,
    /// This chain's producers endorsed a channel for `to_chain`.
    pub endorsed: bool,
}

pub const DAYS: &str = "a proof is kept 1 to 30 days";

/// Why the service would refuse this send, in the service's own words, in
/// the order it would: nothing is signed then. `None`: nothing the plugin
/// can know stands against it.
pub fn refuse_send(s: &Sending) -> Option<String> {
    let refusal = if s.units == 0 {
        Error::ZeroAmount
    } else if s.receiver == 0 {
        Error::NoReceiver
    } else if s.to_chain == s.here {
        Error::ThisChain
    } else if !s.endorsed {
        Error::NoEndorsedChannel
    } else if s.home.is_some_and(|home| home != s.to_chain) {
        Error::WrappedGoesHome
    } else if s.home.is_none() && !s.unrecallable {
        Error::Recallable
    } else if s.home.is_none() && !s.uncancellable {
        Error::Cancellable
    } else if !(1..=30).contains(&s.days) {
        return Some(DAYS.to_string());
    } else {
        return None;
    };
    Some(refusal.message())
}

/// A message from another chain's bridge, read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arriving {
    /// A wrapped token arrives (a `Lock`); false: a token of this chain
    /// comes home (a `Return`).
    pub wrapped: bool,
    pub home_chain: [u8; 32],
    pub home_token: u32,
    pub units: u64,
    pub receiver: u64,
    /// The token's precision, where the message says it (a `Lock`).
    pub precision: Option<u8>,
}

/// Reads a message `from_service` of `from_chain` sent to this chain
/// (`here`). Refused, in the service's words, where the bridge would
/// refuse its delivery whatever else is true.
pub fn arriving(from_service: &str, bytes: &[u8], from_chain: &[u8; 32], here: &[u8; 32]) -> Result<Arriving, String> {
    if from_service != BRIDGE {
        return Err(Error::OnlyBridge.message());
    }
    match payload::unpack(bytes).ok_or_else(|| Error::BadPayload.message())? {
        BridgePayload::Lock(lock) => {
            if lock.token.home != *from_chain {
                return Err(Error::LockNotFromHome.message());
            }
            Ok(Arriving { wrapped: true, home_chain: lock.token.home, home_token: lock.token.token, units: lock.amount, receiver: lock.receiver, precision: Some(lock.precision) })
        }
        BridgePayload::Return(ret) => {
            if ret.token.home != *here {
                return Err(Error::ReturnNotHome.message());
            }
            Ok(Arriving { wrapped: false, home_chain: ret.token.home, home_token: ret.token.token, units: ret.amount, receiver: ret.receiver, precision: None })
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A chain's id from its 64 hex digits.
pub fn chain_id(text: &str) -> Option<[u8; 32]> {
    let text = text.trim();
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}
