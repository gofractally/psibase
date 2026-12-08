//! The interface of the relay app's client plugin (`relay`'s
//! `/client-plugin.wasm`; gofractally/psibase#2448): THE CARRYING
//! INTERFACE, `relay.carrier`, which another app's plugin (the bridge's)
//! asks through the broker.
//!
//! A message's proof, its payload and whether its block is final are on
//! the SENDING chain; whether it was delivered and taken is on the
//! RECEIVING chain. The plugin asks the chain it is on through its own
//! service, and THE OTHER CHAIN THROUGH A PROVIDER the user entered for
//! that chain ([`Api::set_provider`]), by the host's `outside` call
//! (gofractally/psibase#2456), which reaches only hosts on the user's
//! own list.
//!
//! | Asked on | Without a provider of the other chain | With one |
//! |---|---|---|
//! | The receiving chain | `delivered`, `taken`, or `not-received` | `delivered`, `taken`, `not-sent`, `waiting` (with the block from which it can be proven), `ready` |
//! | The sending chain | `not-sent`, or `sent` | `not-sent`, `sent`, `delivered`, `taken` |
//!
//! On the sending chain it does not tell `waiting` from `ready`: that is
//! this chain's merkle service's to say, and a plugin asks only its own
//! service.
//!
//! WHAT THE OTHER CHAIN SAYS IS NOT TRUSTED. It is read, shown as that
//! chain's word (the states of the right-hand column), and handed to
//! this chain, which checks every proof. Nothing else is done with it.
//!
//! A chain is named by its id: 64 hex digits.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The app whose plugin answers.
pub const SERVICE: &str = "relay";

/// How far a message is ([`Carried::state`]).
pub mod state {
    /// The sending chain knows no such message.
    pub const NOT_SENT: &str = "not-sent";
    /// Asked on the sending chain: it was sent. Whether it has arrived
    /// is not known (no provider of the other chain), or it has not.
    pub const SENT: &str = "sent";
    /// Sent; its block is not final yet, or its checkpoint block is not
    /// made yet. `ready_at_block` says from which block of the sending
    /// chain it can be proven.
    pub const WAITING: &str = "waiting";
    /// It can be carried now.
    pub const READY: &str = "ready";
    /// Asked on the receiving chain, with no provider of the sending
    /// chain: it has not been delivered here. It may not have been sent,
    /// may be waiting, or may be ready.
    pub const NOT_RECEIVED: &str = "not-received";
    /// Proven on the receiving chain: it waits in the inbox of the
    /// service it is for, which has not taken it yet.
    pub const DELIVERED: &str = "delivered";
    /// Delivered, and the service it is for has taken it.
    pub const TAKEN: &str = "taken";
}

/// Kinds of failure of this interface, beside the host's own
/// (`psibase_client_plugin::kind`): the text of a failure begins with
/// the kind and a colon.
pub mod failure {
    /// A host of the other chain's provider is not on the user's list of
    /// outside hosts for (the app whose page asks, relay, the host). The
    /// text names the host to allow. The host's own kind.
    pub use psibase_client_plugin::kind::NOT_ALLOWED;
    /// No provider of the other chain is entered ([`super::Api::set_provider`]).
    pub const NO_PROVIDER: &str = "no-provider";
    /// The message cannot be carried yet: `waiting`, or not sent.
    pub const NOT_READY: &str = "not-ready";
    /// The inbox of the service the message is for is full on this
    /// channel: nothing was delivered. The text says how many wait of
    /// what limit. The same call delivers once that service has taken
    /// something: whoever calls decides when to ask again.
    pub const INBOX_FULL: &str = "inbox-full";
}

/// The carrier's answer about one message.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Carried {
    /// One of [`state`]'s.
    pub state: String,
    /// `waiting`: the block of the sending chain from which the message
    /// can be proven; 0: not known.
    pub ready_at_block: u32,
    /// The service that sent it, on the sending chain. Empty where it is
    /// not known. With `delivered` it is this chain's word (proven);
    /// with `waiting` and `ready` it is the provider's.
    pub from_service: String,
    /// The message's payload; empty where it is not known. Whose word it
    /// is: as `from_service`.
    pub payload: Vec<u8>,
}

/// A message that waits in an inbox ([`Waiting::messages`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WaitingMessage {
    pub seq: u64,
    /// The service that sent it, on the sending chain.
    pub from_service: String,
    /// The bytes as sent.
    pub payload: Vec<u8>,
}

/// THE CALLING APP'S OWN INBOX on a channel ([`Api::waiting`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Waiting {
    /// How many messages wait there.
    pub waiting: u32,
    /// The most that may. At it, a delivery for the app's service on
    /// this channel is left out until the service takes something.
    pub limit: u32,
    pub full: bool,
    /// The waiting messages from the number asked, lowest first: at most
    /// 50. Ask again from the last number plus one.
    pub messages: Vec<WaitingMessage>,
}

interface! {
    pub trait Api = "relay.carrier" {
        /// WHAT WAITS FOR THE CALLER: the inbox, on `channel` (hex), of
        /// the service of THE APP WHOSE PLUGIN CALLS, from message number
        /// `first`. There is no argument that names a service: a plugin
        /// learns of its own app's inbox here and of no other.
        fn waiting(channel: String, first: u64) -> Waiting;
        /// Message number `seq` from `from_chain` to `to_chain` (chain ids
        /// in hex; one of the two is the chain the caller is on). See the
        /// table above for what is answered on which chain. Fails with
        /// `not-allowed` where a provider is entered and its host is not
        /// on the user's list.
        fn carried(from_chain: String, to_chain: String, seq: u64) -> Carried;
        /// DELIVERS message `seq` from `from_chain` on the chain the
        /// caller is on, in relay's own transaction: the proofs are
        /// fetched from the provider of `from_chain`, and this chain
        /// checks them. A first message from a chain this chain has no
        /// channel for also registers it, with the proof that its
        /// producers descend from its chain id, in the same transaction,
        /// after the user was asked in the client's own question (which
        /// says that the chain is added and that nobody is trusted by
        /// it); a no is a failure of the kind `declined`.
        /// A message already delivered: answers, and nothing is sent.
        /// The message then waits in the inbox of the service it is for:
        /// taking it is that service's (and the caller's) to do.
        /// Failures: [`failure`]'s, the host's, and the chain's refusal.
        fn carry(from_chain: String, seq: u64);
        /// The provider the user entered for `chain`, for pages of the
        /// app that asks: its root host. Empty: none.
        fn provider(chain: String) -> String;
        /// ENTERS A PROVIDER OF `chain`: the root host of a network that
        /// runs that chain (`example.org`, `example.org:8443`), which the
        /// user types. Empty: removes it. Kept on this device, for the
        /// signed-in user AND THE APP WHOSE PAGE ASKS: an app's page
        /// never changes what another app's page uses.
        ///
        /// THE PLUGIN ASKS TWO HOSTS of a provider: `relay.<root>` and
        /// `merkle.<root>`. Each must be on the user's list of outside
        /// hosts, as its own entry: the list matches a host exactly.
        fn set_provider(chain: String, root: String);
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
