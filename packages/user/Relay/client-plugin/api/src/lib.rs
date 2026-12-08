//! The interface of the relay app's client plugin (`relay`'s
//! `/client-plugin.wasm`; gofractally/psibase#2448): THE CARRYING
//! INTERFACE, `relay.carrier`, which another app's plugin (the bridge's)
//! asks through the broker.
//!
//! WHAT THIS PLUGIN CAN TELL TODAY, AND WHAT IT CANNOT. A client plugin
//! asks its own service on its own chain and nothing else: it cannot ask
//! the other chain. A message's proof, its payload and whether its block
//! is final are on the SENDING chain; whether it was delivered is on the
//! RECEIVING chain. So of a message this plugin says only what the chain
//! it is on knows:
//!
//! | Asked on | It can say | It cannot say |
//! |---|---|---|
//! | The receiving chain | `received`, or `not-received` | Whether the message was sent, whether it is waiting or ready, who sent it, its payload |
//! | The sending chain | `not-sent`, or `sent` | Whether it was received, whether it is waiting or ready, its payload |
//!
//! It never answers `waiting` or `ready`: it does not guess them. And
//! `carry` does not carry: it says, in words, that this page cannot yet,
//! and gives the command of the carrier program that does. (What a page's
//! carrier needs is in `../../INTERFACE.md`, "How a page's carrier
//! reaches the other chain".)
//!
//! A chain is named by its id: 64 hex digits.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The app whose plugin answers.
pub const SERVICE: &str = "relay";

/// How far a message is ([`Carried::state`]).
pub mod state {
    /// The sending chain, asked, knows no such message.
    pub const NOT_SENT: &str = "not-sent";
    /// The sending chain, asked, has sent it. Whether it has been
    /// received is not known here. ONLY THE PARTIAL PLUGIN answers this.
    pub const SENT: &str = "sent";
    /// Sent; its block is not final yet. Not answered by the partial
    /// plugin: it needs the other chain.
    pub const WAITING: &str = "waiting";
    /// It can be received. Not answered by the partial plugin: it needs
    /// the other chain.
    pub const READY: &str = "ready";
    /// The receiving chain, asked, has not been given it: it may not
    /// have been sent, may be waiting, or may be ready. ONLY THE PARTIAL
    /// PLUGIN answers this.
    pub const NOT_RECEIVED: &str = "not-received";
    /// It was received on the chain it is for.
    pub const RECEIVED: &str = "received";
}

/// The carrier's answer about one message.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Carried {
    /// One of [`state`]'s.
    pub state: String,
    /// `waiting`: the block of the sending chain from which the message
    /// can be proven; 0: not known. Always 0 from the partial plugin.
    pub ready_at_block: u32,
    /// The service that sent it, on the sending chain. Empty where it is
    /// not known: always, from the partial plugin.
    pub from_service: String,
    /// The message's payload, as the sending chain has it. Empty where it
    /// is not known: always, from the partial plugin.
    pub payload: Vec<u8>,
}

interface! {
    pub trait Api = "relay.carrier" {
        /// Message number `seq` from `from_chain` to `to_chain` (chain ids
        /// in hex; one of the two is the chain the caller is on). See the
        /// table above for what is answered on which chain.
        fn carried(from_chain: String, to_chain: String, seq: u64) -> Carried;
        /// Delivers message `seq` from `from_chain` on the chain the
        /// caller is on, in relay's own transaction. THE PARTIAL PLUGIN
        /// CANNOT: unless the message is already delivered here (not an
        /// error: it answers), it fails with words that say so and give
        /// the carrier program's command for the channel.
        fn carry(from_chain: String, seq: u64);
    }
}

/// The app's own interface: what every client plugin answers.
pub mod app {
    use super::*;
    interface! {
        pub trait Api = "relay" {
            fn login(user: String, service: String, chain: String);
        }
    }
}
