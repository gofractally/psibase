//! The records of a sign-in service's LAST SAY over a transaction: what the
//! client asks the plugin of the service that signs for an account, before
//! it signs, and what that plugin answers.
//!
//! THE SHAPES ONLY. The interface they travel in (`last_say`), the handler
//! that takes it from the host alone, and the client's side of the ask are
//! not here. Until they are, a client MUST REFUSE the call in words (not
//! built at this commit: no client in the tree is asked it or asks it).
//! What is here is what both sides pack, so that the contract's number
//! does not move again when they come.
//!
//! THE TWO BOUNDS ARE ON THE TYPES (`#[psio(max = N)]`). Whoever unpacks
//! one of these records (`psio::from_pssz`, a checked view) is refused a
//! list that is longer, in psio's words, and has no function to remember.
//! A WRITER is not held by `psio::to_pssz`, which packs what it is given;
//! `psio::try_to_pssz` refuses what a reader would.

use crate::host::{Action, Stored};
use crate::names::AccountNumber;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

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
    /// [`crate::host::MAX_ACTIONS`], a transaction's own bound. (The
    /// attribute takes a figure and not a name: it is that constant's 64,
    /// and a test holds the two together.)
    ///
    /// An action's bytes have no figure of their own, here or in the
    /// broker: what bounds them is the transaction they are in, which the
    /// chain holds to the size it gives a block. So the body of the ask is
    /// the whole transaction, and is bounded as one.
    #[psio(max = 64)]
    pub actions: Vec<Stored>,
}

/// The most actions a sign-in service's plugin has the parent send instead
/// ([`Said::Parent`]): the length of the LIST of one answer.
///
/// That a transaction is passed up through at most 4 parents on its way to
/// the person is another bound and is the broker's: nothing in this crate
/// counts parents.
pub const MAX_PARENT: usize = 4;

/// What a sign-in service's plugin says of a [`Sending`] when it says yes.
/// (That the person has to decide first, and that it refuses, are failures
/// of the kinds there already are: [`crate::kind::NEEDS_USER`],
/// [`crate::kind::REFUSED`].)
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum Said {
    /// Send it as it is.
    Go,
    /// The parent sends these instead: at most [`MAX_PARENT`] actions (the
    /// attribute's 4 is that constant: a test holds the two together) of
    /// the ANSWERING plugin's own service, as it adds any ([`Action`]).
    /// The client stamps them with that service and sends them as the
    /// parent the host named.
    ///
    /// An action here that NAMES a service (`service` Some: the form a
    /// plugin uses for a service its app is the front of) is refused by
    /// the client, whatever that app is the front of: a sign-in service
    /// answers for itself and for no other service. (A client must refuse
    /// it; not built at this commit.)
    Parent(#[psio(max = 4)] Vec<Action>),
}
