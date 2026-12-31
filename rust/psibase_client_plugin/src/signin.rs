//! The records of a sign-in service's LAST SAY over a transaction: what the
//! client asks the plugin of the service that signs for an account, before
//! it signs, and what that plugin answers.
//!
//! THE SHAPES ONLY. The interface they travel in (`last_say`), the handler
//! that takes it from the host alone, and the client's side of the ask are
//! not here: until they are, a client refuses the call in words. What is
//! here is what both sides pack, so that the contract's number does not
//! move again when they come.

use crate::host::{Action, Stored};
use crate::names::AccountNumber;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The most actions of the transaction a sign-in service is asked about: a
/// transaction's own bound, which the broker holds every transaction to
/// (`psibase_broker::MAX_ACTIONS`; this crate cannot name the broker, which
/// is built on it: the two are one figure).
///
/// An action's bytes have no figure of their own, here or in the broker:
/// what bounds them is the transaction they are in, which the chain holds
/// to the size it gives a block. So the body of the ask is the whole
/// transaction, and is bounded as one.
pub const MAX_ACTIONS: usize = 64;

/// The transaction a sign-in service is asked about, whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sending {
    /// The number of this ask.
    pub id: u64,
    /// The app whose plugin submitted the transaction.
    pub app: AccountNumber,
    /// The app whose view began the chain of requests it was submitted in.
    pub origin: AccountNumber,
    /// The account the transaction is sent as.
    pub sender: AccountNumber,
    /// The next account up the path the person is acting through, as the
    /// HOST holds it (it is not read from the chain). 0: there is none,
    /// the sender signs.
    pub parent: AccountNumber,
    /// Every action of the transaction, in its order: at most
    /// [`MAX_ACTIONS`].
    pub actions: Vec<Stored>,
}

/// What a sign-in service's plugin says of a [`Sending`] when it says yes.
/// (That the person has to decide first, and that it refuses, are failures
/// of the kinds there already are: [`crate::kind::NEEDS_USER`],
/// [`crate::kind::REFUSED`].)
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum Said {
    /// Send it as it is.
    Go,
    /// The parent sends these instead: actions of the ANSWERING plugin's
    /// own service, as it adds any ([`Action`]). The client stamps them
    /// with that service and sends them as the parent the host named.
    Parent(Vec<Action>),
}
