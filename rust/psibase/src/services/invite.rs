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
    pub id: u32,

    /// The id of the credential associated with the invite
    pub cid: u32,

    /// The creator of the invite object
    pub inviter: AccountNumber,

    /// Represents the number of accounts this invite can be used to create
    pub numAccounts: u16,

    /// A flag that represents whether to use hooks to notify the inviter when the invite is updated
    pub useHooks: bool,

    /// The encrypted secret used to redeem the invite
    pub secret: String,
}

/// What became of a gift invite ([`GiftRecord::state`]).
/// Nobody has used it. (It may be past `expires`: then it can no longer be
/// used, and anybody may send `reclaim`.)
pub const GIFT_OPEN: u8 = 0;
/// It created `account`.
pub const GIFT_USED: u8 = 1;
/// The inviter took it back (`delInvite`) before anybody used it.
pub const GIFT_CANCELLED: u8 = 2;
/// It ran out unused and what it held went back to the inviter (`reclaim`).
pub const GIFT_EXPIRED: u8 = 3;

/// The terms of a gift invite (`giftInvite`): what the account it creates is
/// given, and the favor the inviter shows it by that. Kept after the invite
/// is used, cancelled or reclaimed. It holds no secret.
#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct GiftRecord {
    /// The id of the invite
    pub id: u32,
    /// Who made the invite and paid for it
    pub inviter: AccountNumber,
    /// The token `fuel` and `gift` are in: the one resources were billed in
    /// when the invite was made. 0 where nobody billed then: there was no
    /// token, and both amounts are 0.
    pub token: u32,
    /// What the new account is given as fuel, in the token's smallest unit
    pub fuel: crate::services::token_types::Quantity,
    /// What the new account is given to spend, in the token's smallest unit
    pub gift: crate::services::token_types::Quantity,
    /// The favor shown, as the `favor` service records it:
    /// `fuel + gift` in the smallest steps of favor's unit `PSI` (4 decimal places).
    /// 0 where none is recorded: a host's invite, and every invite made on a
    /// network with no favor service
    pub favor: u64,
    /// From when on the invite cannot be used
    pub expires: crate::TimePointSec,
    /// One of the `GIFT_` values
    pub state: u8,
    /// The account it created; the null account while there is none
    pub account: AccountNumber,
    /// Made by a host's sign-up (`hostInvite`) and not by a person: no favor
    /// is recorded when it is used, and `favor` is 0
    pub fromHost: bool,
}

#[derive(
    Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText,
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
pub const KIND_DEPOSIT: crate::services::tokens::Kind = crate::services::tokens::Kind::FIRST_FREE;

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
    use crate::services::auth_sig::{KeySpec, SubjectPublicKeyInfo};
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

    /// Creates an invite that makes ONE account and funds it: a favor the
    /// sender shows the new account. Returns the invite's id.
    ///
    /// `fuel` becomes the new account's fuel, all of it. `gift` is sent to
    /// the new account and WAITS for it (`{invite, account, pending}`) until
    /// the account accepts the token and takes it. Both are in the token
    /// resources are billed in and are taken now from the sender's deposit
    /// ([`super::KIND_DEPOSIT`]), with `getGiftCost()` for the transaction
    /// that creates the account.
    ///
    /// When the invite is used, the `favor` service records the favor shown:
    /// `fuel + gift` in the sender's favor, in its denomination `PSI`. On a
    /// network with no favor service the invite is made all the same, its
    /// record holds no favor (0) and nothing is called when it is used. An
    /// invite nobody used gives `fuel + gift` back to the sender's deposit:
    /// by `delInvite`, or, once it has expired, by anybody's `reclaim`.
    ///
    /// WHERE NOBODY BILLS (`transact` names no billing service) there is no
    /// fuel and no token to give in: the invite is made with `fuel` 0 and
    /// `gift` 0, and with those only. Nothing is taken from a deposit, its
    /// record holds token 0, and it makes its one account like any other.
    #[action]
    fn giftInvite(inviteId: u32, payload: Vec<u8>, fuel: Quantity, gift: Quantity) -> u32 {
        unimplemented!()
    }

    /// The invite a host's sign-up makes: `giftInvite` in everything but
    /// the favor. None is recorded when the invite is used, and its record
    /// says `fromHost`.
    #[action]
    fn hostInvite(inviteId: u32, payload: Vec<u8>, fuel: Quantity, gift: Quantity) -> u32 {
        unimplemented!()
    }

    /// What `giftInvite` takes from the deposit beyond `fuel + gift`: the
    /// fuel of the invite's credential. Nothing where billing is off, and
    /// where nobody bills.
    #[action]
    fn getGiftCost() -> Quantity {
        unimplemented!()
    }

    /// Called by an invite credential (not a user account) to create the specified
    /// account. The new account is authorized by the specified public key,
    /// which is both its owner key and its active key.
    #[action]
    fn createAccount(account: AccountNumber, accountKey: SubjectPublicKeyInfo) {
        unimplemented!()
    }

    /// `createAccount` for an account with an owner key and an active key,
    /// each with the sequence value it was derived with: the account a
    /// sign-up makes (`auth-sig::newAccount`). Called by an invite credential.
    /// The new account's recovery partner is the account that made the invite.
    #[action]
    fn newAccount(account: AccountNumber, owner: KeySpec, active: KeySpec) {
        unimplemented!()
    }

    /// Redeem the same invite for a hashed primary account. The spelling
    /// travels to Accounts, and the inviter remains the recovery partner.
    #[action]
    fn newNamed(name: String, owner: KeySpec, active: KeySpec) {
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

    /// Returns to the inviter's deposit what an EXPIRED invite still holds,
    /// and deletes the invite: `delInvite`, for anybody, once the invite can
    /// no longer be used. The return value contains the refund quantity.
    #[action]
    fn reclaim(inviteId: u32) -> Quantity {
        unimplemented!()
    }

    /// The terms of a gift invite and what became of it; nothing for an id
    /// that never was one. It holds no secret. `account`, the account the
    /// invite made, is told to the invite's maker and to the invite
    /// service's own accounts; for any other sender it is the null account.
    #[action]
    fn getGift(inviteId: u32) -> Option<crate::services::invite::GiftRecord> {
        unimplemented!()
    }

    /// The gift invites `inviter` made, whatever became of them, by id: at
    /// most `limit` (never more than 100) of those whose id is above `after`.
    /// Each as `getGift` says it to the sender.
    #[action]
    fn getGifts(
        inviter: AccountNumber,
        after: Option<u32>,
        limit: u16,
    ) -> Vec<crate::services::invite::GiftRecord> {
        unimplemented!()
    }

    /// What `inviter`'s deposit with this service holds, in the token
    /// resources are billed in. For this service's own query service.
    #[action]
    fn getDeposit(inviter: AccountNumber) -> Quantity {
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

    /// The invite `inviteId`, which `inviter` made, was used: it created
    /// `account`. The inviter's to read (the query `consumed`).
    #[event(history)]
    pub fn consumed(inviteId: u32, inviter: AccountNumber, account: AccountNumber) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
