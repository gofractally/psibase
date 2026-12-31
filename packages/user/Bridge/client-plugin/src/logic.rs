//! What the bridge's client plugin decides and builds: which actions a
//! command is (the service's number, the method's number, packed
//! arguments), in which order, and what is refused before anything is
//! signed.

use bridge_core::{Error, KIND_DEPOSIT};
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::{AccountNumber, Checksum256, Memo, MethodNumber, ServiceWrapper};
use psibase_client_plugin::method;

/// The bridge's account, as the texts that carry it name it.
pub const BRIDGE: &str = "bridge";
/// The bridge's account: its number, made from that name when this is
/// compiled.
pub const BRIDGE_ACCOUNT: AccountNumber = AccountNumber::from_name(BRIDGE);
const _: () = assert!(BRIDGE_ACCOUNT.value != 0, "BRIDGE is an account's name");

/// The memos of the user's own transfers into and out of the deposit.
pub mod memo {
    pub const TO_SEND: &str = "to send to another network";
    pub const RECEIVED: &str = "received from another network";
}

/// An action of a transaction: the sender is the signed-in account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    pub service: AccountNumber,
    pub method: MethodNumber,
    pub data: Vec<u8>,
}

/// An action the token service's wrapper packed: its service and its
/// method are the numbers the wrapper holds.
fn of_tokens(action: psibase::Action) -> Act {
    Act {
        service: action.service,
        method: action.method,
        data: action.rawData,
    }
}

fn of_bridge(method: MethodNumber, data: Vec<u8>) -> Act {
    Act {
        service: BRIDGE_ACCOUNT,
        method,
        data,
    }
}

fn memo_of(text: &str) -> Memo {
    Memo::new(text.to_string()).expect("the bridge's memos are short")
}

/// `{bridge, user, 16}`: what the bridge holds for an account.
pub fn deposit(user: AccountNumber) -> Address {
    Address::held(BRIDGE_ACCOUNT, user, KIND_DEPOSIT)
}

/// `bridge.open(token)`: once for a token of this chain, before its first deposit.
pub fn open(token: u32) -> Act {
    of_bridge(method!("open"), psio::to_pssz(&(token,)))
}

/// `tokens.transfer`: out of the user's balance into their deposit.
pub fn into_deposit(user: AccountNumber, token: u32, units: u64) -> Act {
    of_tokens(Tokens::pack().transfer(
        token,
        Address::own(user),
        deposit(user),
        Quantity::new(units),
        memo_of(memo::TO_SEND),
        vec![],
        psibase::services::tokens::TransferFlags::NONE,
        psibase::services::tokens::Terms::NONE,
    ))
}

/// `bridge.send(token, amount, toChain, receiver, days)`.
pub fn bridge_send(
    token: u32,
    units: u64,
    to_chain: &[u8; 32],
    receiver: AccountNumber,
    days: u16,
) -> Act {
    let to_chain: Checksum256 = *to_chain;
    of_bridge(
        method!("send"),
        psio::to_pssz(&(token, Quantity::new(units), to_chain, receiver, days)),
    )
}

/// `tokens.accept(token)`: the user holds a balance of the token from now on.
pub fn accept(token: u32) -> Act {
    of_tokens(Tokens::pack().accept(token))
}

/// `tokens.transfer`: out of the user's deposit into their balance.
pub fn out_of_deposit(user: AccountNumber, token: u32, units: u64) -> Act {
    of_tokens(Tokens::pack().transfer(
        token,
        deposit(user),
        Address::own(user),
        Quantity::new(units),
        memo_of(memo::RECEIVED),
        vec![],
        psibase::services::tokens::TransferFlags::NONE,
        psibase::services::tokens::Terms::NONE,
    ))
}

/// WHAT THE RELAY APP'S PLUGIN PROVED INTO A TRANSACTION, read: the
/// first four arguments of `bridge.receive`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proven {
    pub channel: Checksum256,
    pub checkpoint: Option<relay_core::CheckpointClaim>,
    pub events: relay_core::EventsClaim,
    pub record: relay_core::Record,
}

/// Reads the relay app's answer (`relay_client_api::Proven`): the
/// channel's 32 bytes and the pssz of each claim and of the record.
/// None: it is not that.
pub fn proven(
    channel: &[u8],
    checkpoint: Option<&[u8]>,
    events: &[u8],
    record: &[u8],
) -> Option<Proven> {
    Some(Proven {
        channel: channel.try_into().ok()?,
        checkpoint: match checkpoint {
            Some(bytes) => Some(psio::from_pssz(bytes).ok()?),
            None => None,
        },
        events: psio::from_pssz(events).ok()?,
        record: psio::from_pssz(record).ok()?,
    })
}

/// `bridge.receive(channel, checkpoint, events, record, body)`: alone in
/// its transaction, which carries the proof. Anyone's to send.
pub fn receive(proven: &Proven, body: &[u8]) -> Act {
    of_bridge(
        method!("receive"),
        psio::to_pssz(&(
            proven.channel,
            proven.checkpoint.clone(),
            proven.events.clone(),
            proven.record.clone(),
            body.to_vec(),
        )),
    )
}

/// `bridge.listen(chain)`: the bridge declares to relay the channel it
/// listens on for a chain, the endorsed one. Anyone's to send.
pub fn listen(chain: &[u8; 32]) -> Act {
    let chain: Checksum256 = *chain;
    of_bridge(method!("listen"), psio::to_pssz(&(chain,)))
}

/// `bridge.refund(channel, seq, body)`: a voided transfer, back into its
/// sender's deposit. Anyone's to send.
pub fn refund(channel: &[u8; 32], seq: u64, body: &[u8]) -> Act {
    let channel: Checksum256 = *channel;
    of_bridge(
        method!("refund"),
        psio::to_pssz(&(channel, seq, body.to_vec())),
    )
}

/// The body of the notice that says transfer `seq`, whose body is
/// `body`, was voided: what anybody rebuilds.
pub fn notice_body(seq: u64, body: &[u8]) -> Vec<u8> {
    bridge_core::payload::pack_voided(&bridge_core::payload::Voided {
        seq,
        bodyHash: psibase::sha256(body),
    })
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// A body as a link carries it: base64 with `-` and `_`, no padding.
pub fn body_text(body: &[u8]) -> String {
    let mut out = String::with_capacity(body.len().div_ceil(3) * 4);
    for chunk in body.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..=chunk.len() {
            out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// And back. None: it is not that, or is longer than a body can be.
pub fn body_of(text: &str) -> Option<Vec<u8>> {
    bytes_of(text, 2800)
}

/// The most a transfer's proof may be: relay's 32 KiB.
pub const MOST_PROOF: usize = 32 * 1024;

fn bytes_of(text: &str, most: usize) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() > most || text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.as_bytes().chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= (B64.iter().position(|b| b == c)? as u32) << (18 - 6 * i);
        }
        for i in 0..chunk.len() - 1 {
            out.push((n >> (16 - 8 * i)) as u8);
        }
        // What is left over in the last digit says nothing: it must be nothing.
        if chunk.len() < 4 && n >> (8 * (4 - chunk.len())) << (8 * (4 - chunk.len())) != n {
            return None;
        }
    }
    Some(out)
}

/// What a link is: `/receive?from=<chain>&n=<seq>&body=<body>`.
pub fn link(from_chain: &str, seq: u64, body: &[u8]) -> String {
    format!(
        "/receive?from={from_chain}&n={seq}&body={}",
        body_text(body)
    )
}

/// SEND: one transaction. `opened`: deposits of the token are open at the
/// bridge already (it was sent before, or it is a wrapped token); where
/// they are not, `open` goes first.
pub fn send_actions(
    user: AccountNumber,
    token: u32,
    units: u64,
    to_chain: &[u8; 32],
    receiver: AccountNumber,
    days: u16,
    opened: bool,
) -> Vec<Act> {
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
/// the second transaction of every receive of one's own: the first
/// carries the proof, and a proof goes only with the app's own actions.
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

pub const DAYS: &str = "a transfer is given 1 to 22 days to be received";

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
    } else if !(bridge_core::MIN_DAYS..=22).contains(&s.days) {
        return Some(DAYS.to_string());
    } else {
        return None;
    };
    Some(refusal.message())
}

/// WHAT A WORD IN THE BRIDGE'S OWN ADDRESS NAMES. The page about a token is
/// at the issuer's address, `https://bridge.<network>/token/<name or
/// number>/terms`, where a name is the name THIS issuer gave the token: the
/// wallet's link to the terms of `bridge.alpha-psi` ends in
/// `/token/alpha-psi/terms`. So one word that is a name is first read as
/// that token of the bridge's: `Some("bridge.alpha-psi")`. `None` for
/// what is not one word of a name's letters (a number, `#7`, a label
/// with its issuer such as `alice.gold`): that is read as the wallet
/// reads what a person types, and so is a word under which the bridge
/// has no token (the wallet reads `psi` as the token `psi` of the
/// account `psi`).
pub fn named_by_bridge(word: &str) -> Option<String> {
    let word = word.trim();
    let mut letters = word.bytes();
    let first = letters.next()?;
    let a_name = first.is_ascii_lowercase()
        && word.len() <= tokens_core::name::MAX_NAME
        && letters.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    a_name.then(|| format!("{BRIDGE}.{word}"))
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

/// Whether a text reads as an account's name: a letter, then letters,
/// digits and hyphens, 18 at most.
pub fn is_account_name(text: &str) -> bool {
    let bytes = text.as_bytes();
    (1..=18).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

/// "received from <network>", within the ledger's 80 bytes: the name is
/// cut, never the words. No name: [`memo::RECEIVED`].
pub fn take_memo(network: &str) -> String {
    if network.is_empty() {
        return memo::RECEIVED.to_string();
    }
    const BEFORE: &str = "received from ";
    let mut room = (80 - BEFORE.len()).min(network.len());
    while !network.is_char_boundary(room) {
        room -= 1;
    }
    format!("{BEFORE}{}", &network[..room])
}

/// An amount in a token's smallest unit as a person writes it, with the
/// token's decimal places. 128 bits wide: a running total can be more
/// than one 64-bit amount.
pub fn decimal_wide(units: u128, precision: u8) -> String {
    let digits = units.to_string();
    let places = precision as usize;
    if places == 0 {
        return digits;
    }
    let padded = format!("{digits:0>width$}", width = places + 1);
    let (whole, part) = padded.split_at(padded.len() - places);
    format!("{whole}.{part}")
}

/// How far a connection is, from what relay holds of it ([`crate::api::link`]).
pub fn link_status(endorsed: bool, any_one_producer: bool) -> &'static str {
    match (endorsed, any_one_producer) {
        (false, _) => crate::api::link::PROPOSED,
        (true, true) => crate::api::link::ONE_PRODUCER,
        (true, false) => crate::api::link::CONNECTED,
    }
}
