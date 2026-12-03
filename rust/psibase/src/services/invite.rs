pub use crate::services::auth_sig::SubjectPublicKeyInfo;
use crate::AccountNumber;
use async_graphql::{InputObject, SimpleObject};


#[derive(
    Debug,
    Clone,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "InviteRecordInput")]
/// An invite object
pub struct InviteRecord {
    /// The id of the invite (not sequential)
    id: u32,

    /// The id of the credential associated with the invite
    cid: u32,

    /// The creator of the invite object
    inviter: AccountNumber,

    /// Represents the number of accounts this invite can be used to create
    numAccounts: u16,

    /// A flag that represents whether to use hooks to notify the inviter when the invite is updated
    useHooks: bool,

    /// The encrypted secret used to redeem the invite
    secret: String,
}

#[derive(
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct InvPayload {
    pub fingerprint: Vec<u8>,
    pub secret: String,
}

/// This interface should be implemented by a service that wants to handle hooks from the invite service
/// to be notified when an event occurs related to an invite.
/// The escrow type, of the invite service's own, of an inviter's deposit:
/// `invite.<inviter>.<KIND_DEPOSIT>` in the token resources are billed in.
/// An inviter pays for invites by transferring into it; what an invite did
/// not use comes back to it, and the inviter withdraws from it when they like.
pub const KIND_DEPOSIT: u8 = crate::services::tokens2::KIND_FIRST_FREE;

#[crate::service(
    name = "invite-hk",
    actions = "hooks_actions",
    wrapper = "hooks_wrapper",
    structs = "hooks_structs",
    dispatch = false,
    pub_constant = false,
    psibase_mod = "crate"
)]
#[allow(non_snake_case, unused_variables)]
pub mod InviteHooks {
    use crate::AccountNumber;

    /// Called on the invite creator when the invite is accepted
    #[action]
    fn onInvAccept(inviteId: u32, accepter: AccountNumber) {
        unimplemented!()
    }
}

/// This service facilitates the creation and redemption of invites
///
/// Invites are generic and their acceptance can, but does not always, result
/// in the creation of a new account. This service can be used
/// by third party applications to streamline their user onboarding.
#[crate::service(name = "invite", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::services::auth_sig::SubjectPublicKeyInfo;
    use crate::services::token_types::Quantity;
    use crate::{AccountNumber, TimePointSec};

    #[action]
    fn init() {
        unimplemented!()
    }

    /// Publishes this service's offers for its two escrow types in the token
    /// resources are billed in, so that an inviter's transfer into their
    /// deposit ([`super::KIND_DEPOSIT`]) opens it. Anybody may call it, any
    /// number of times: send it ahead of the first deposit.
    #[action]
    fn openDeposits() {
        unimplemented!()
    }

    /// Returns the current minimum cost of creating an invite that can create the specified number of
    /// accounts.
    #[action]
    fn getInvCost(numAccounts: u16) -> Quantity {
        unimplemented!()
    }

    /// Creates and stores a new invite object that can be used to create new accounts
    /// Returns the ID of the newly created invite
    ///
    /// Parameters:
    /// - `inviteId` is the id of the invite (could be randomly generated)
    /// - `payload` is a packed payload containing various important invite data like the
    ///             key fingerprint and an encrypted secret.
    /// - `numAccounts` is the number of accounts this invite can be used to create
    /// - `useHooks` is a flag that indicates whether to use hooks to notify the caller when
    ///    the invite is updated
    /// - `resources` is the amount of resources stored in the invite (used when creating
    ///               new accounts), in the token resources are billed in. It is taken from
    ///               the caller's deposit with this service, which must hold at least that
    ///               much. Use the query interface to check the resources required for an
    ///               invite of the specified number of accounts.
    ///
    /// If `useHooks` is true, the caller must be an account with a service deployed on it
    /// that implements the InviteHooks interface.
    #[action]
    fn createInvite(
        inviteId: u32,
        payload: Vec<u8>,
        numAccounts: u16,
        useHooks: bool,
        resources: Quantity,
    ) -> u32 {
        unimplemented!()
    }

    /// Called by an invite credential (not a user account) to create the specified
    /// account. The new account is authorized by the specified public key.
    #[action]
    fn createAccount(account: AccountNumber, accountKey: SubjectPublicKeyInfo) {
        unimplemented!()
    }

    /// The sender accepts an invite.
    /// Calling this action also requires that the sender authorizes the transaction with the
    /// proof for the credential associated with the invite.
    #[action]
    fn accept(inviteId: u32) {
        unimplemented!()
    }

    /// Delete the invite and associated data.
    /// Can only be called by the invite creator.
    ///
    /// If the invite was holding a balance of tokens, the tokens are refunded to the invite creator.
    /// The return value contains the refund quantity.
    #[action]
    fn delInvite(inviteId: u32) -> Quantity {
        unimplemented!()
    }

    /// Called synchronously by other services to retrieve the specified invite record
    #[action]
    fn getInvite(inviteId: u32) -> Option<crate::services::invite::InviteRecord> {
        unimplemented!()
    }

    /// Gets the expiration date of the specified invite
    #[action]
    fn getExpDate(inviteId: u32) -> TimePointSec {
        unimplemented!()
    }

    #[event(history)]
    pub fn updated(inviteId: u32, actor: AccountNumber, event: String) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
