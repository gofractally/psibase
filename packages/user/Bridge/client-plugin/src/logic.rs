//! What the bridge's client plugin decides and builds, with nothing of the
//! client in it: which actions a command is (service, method, packed
//! arguments), in which order, and what is refused before anything is
//! signed.
//!
//! The service's chain tests include this file by its path
//! (`service/src/tests.rs`) and push exactly these lists, so what the
//! plugin sends is what was tested against the real token service.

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

/// `bridge.receive(channel, seq)`: the bridge takes a delivered message
/// out of relay's inbox and deals with it. Anyone's to send.
pub fn receive(channel: &[u8; 32], seq: u64) -> Act {
    let channel: Checksum256 = *channel;
    of_bridge("receive", psio::to_pssz(&(channel, seq)))
}

/// `bridge.apply(channel, seq)`: a held message is tried again.
pub fn apply(channel: &[u8; 32], seq: u64) -> Act {
    let channel: Checksum256 = *channel;
    of_bridge("apply", psio::to_pssz(&(channel, seq)))
}

/// RECEIVE: one transaction. The bridge's `receive`, then, with `take`,
/// out of `(user, token, units)`'s deposit into its balance.
pub fn receive_actions(channel: &[u8; 32], seq: u64, take: Option<(AccountNumber, u32, u64)>) -> Vec<Act> {
    let mut actions = vec![receive(channel, seq)];
    if let Some((user, token, units)) = take {
        actions.extend(take_actions(user, token, units));
    }
    actions
}

/// The most messages received in one transaction when a full inbox is emptied.
pub const DRAIN_AT_ONCE: usize = 8;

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
/// once its account accepted it (accepting again changes nothing). Also
/// the second transaction of every receive of one's own: the first is the
/// relay app's delivery, which is not this app's to build.
pub fn take_actions(user: AccountNumber, token: u32, units: u64) -> Vec<Act> {
    vec![accept(token), out_of_deposit(user, token, units)]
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
