#![allow(non_snake_case)]

use crate::{AccountNumber, Claim};

pub const MIN_ALLOWED_ACCOUNT_LENGTH: u8 = 8;
// TODO: tables
#[derive(
    Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde,
)]
pub struct Account {
    pub accountNum: AccountNumber,
    pub authService: AccountNumber,
    pub authSequence: u64,
    /// The sequence of the account's last sequenced transaction
    /// (gofractally/psibase#2512); 0 if none
    pub txSequence: u32,
    /// Primary name encoded as 24 padded base-38 digits.
    pub fullName: u128,
    /// Bit 0 ([`HELD`]): the account is held by administration. The
    /// other bits are reserved and 0.
    pub state: u8,
}

/// The bit of [`Account::state`] that says the account is held by
/// administration (`freeze` sets it, `unfreeze` clears it). While it is
/// set nothing can be done as the account: `decider` answers `accounts`
/// for it, which says no to every question of authority. Reading stays
/// open: a held account still signs in, and its auth service, its
/// `authSequence` and the rows other services keep for it are as they
/// were.
pub const HELD: u8 = 1;

/// Who owns an account. One kind so far: a key. A later kind is one more
/// variant after the last, which leaves the packed form of a key as it
/// is. An account with no owner has none of these: `ownerOf` answers
/// `owner` absent.
///
/// The owner of an account acts as it without its auth service being
/// asked, through `transact::asOwner`. In JSON a key owner is
/// `{"Key":{"verifier":"<64 hex digits>","rawData":"<hex>"}}`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
    async_graphql::Union,
)]
pub enum Owner {
    /// A key, as a transaction's claim carries it: the hash of the code
    /// that checks the key, all 32 bytes, and the key's bytes.
    Key(Claim),
}

/// What `ownerOf` answers: the account's owner, if it has one, and its
/// `ownerSequence`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Ownership {
    pub owner: Option<Owner>,
    /// 0 for an account that never had an owner, 1 with its first owner,
    /// and one more at every change of owner.
    pub ownerSequence: u64,
}

/// `cause` of `ownerChanged`: the account was made with this owner
/// (`newOwned`).
pub const OWNER_CREATED: u8 = 0;
/// `cause` of `ownerChanged`: the account had no owner and took this one
/// (`claimOwner`).
pub const OWNER_CLAIMED: u8 = 1;

impl Account {
    pub fn display_name(&self) -> String {
        let mut name = crate::unpack_account_name(self.fullName);
        if self.accountNum.is_subaccount() {
            name.push('+');
            name.push_str(&self.accountNum.subaccount().to_string());
        }
        name
    }
}

/// What `newAccount` does when the account exists (C++
/// `enum class NewAccountMode : std::uint8_t`, a reflected enum): its
/// number in PSSZ and in a key, its C++ name in JSON (`"keepExisting"`,
/// `"matchExisting"`, `"requireNew"`; the number is read too). Any other
/// number is refused wherever one is read. C++ states that with an
/// invariant, which names the schema node (`Custom{Enum, "NewAccountMode"}`);
/// the id is declared here for the same node.
#[repr(u8)]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[serde(rename_all = "camelCase")]
#[psio(custom = "NewAccountMode")]
pub enum NewAccountMode {
    /// An existing account will be unchanged.
    KeepExisting,
    /// If the account already exists, it must match the parameters that
    /// are passed to `newAccount`: idempotent account creation.
    MatchExisting,
    /// The account must not already exist.
    RequireNew,
}

#[crate::service(name = "accounts", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::*;
    use crate::{services::transact::ServiceMethod, AccountNumber, Claim};

    #[action]
    fn init() {
        unimplemented!()
    }

    #[action]
    fn preapproveAcc(name: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn newAccount(name: AccountNumber, authService: AccountNumber, mode: NewAccountMode) -> bool {
        unimplemented!()
    }

    #[action]
    fn newNamed(name: String, authService: AccountNumber, mode: NewAccountMode) -> bool {
        unimplemented!()
    }

    /// Makes the account `name` as `newAccount` does, under the same
    /// rule for who may make it, with the key `owner` as its owner
    /// (`ownerSequence` 1, `ownerChanged` with `OWNER_CREATED`). `owner`
    /// must be among the claims of the transaction, so the key has
    /// signed it, and must name the code that a verifier allowed for its
    /// type of key holds now. `accounts` holds that code from then on
    /// (`setcode::holdCode`): the owner goes on signing under it whatever
    /// the verifier's account is given later. Aborts for the name of a
    /// sub-account, which takes no owner.
    ///
    /// Answers whether the account was made. An account that exists is
    /// left as it is, its owner too: `mode` decides as for `newAccount`,
    /// and `MatchExisting` also asks that its owner is this key.
    #[action]
    fn newOwned(
        name: AccountNumber,
        authService: AccountNumber,
        mode: NewAccountMode,
        owner: Claim,
    ) -> bool {
        unimplemented!()
    }

    /// The sender, an account with no owner, takes the key `owner` as
    /// its owner, at once (`ownerSequence` 1, `ownerChanged` with
    /// `OWNER_CLAIMED`). The account's auth service decides whether it
    /// is sent, and it is a change of who controls the account: the
    /// owner's key replaces the auth service (`setAuthServ` through
    /// `transact::asOwner`). An auth service that asks more for
    /// `setAuthServ` than for an ordinary action asks the same for this
    /// one (`auth-sig`: the owner key; `auth-multi`: the control rule).
    /// `owner` is held to what `newOwned` holds it to, and its code is
    /// held the same way.
    ///
    /// Aborts if the sender has an owner. Aborts if the sender is held,
    /// whoever calls: a held account takes no owner. Aborts for a
    /// sub-account, whoever is behind the send: it takes no owner, and
    /// the owner of its base account acts for it through the base
    /// account (`asOwner` of `transact::runAs`).
    #[action]
    fn claimOwner(owner: Claim) {
        unimplemented!()
    }

    /// The owner of `account` and its `ownerSequence`. An account that
    /// has no owner, or does not exist, has none and the sequence 0.
    #[action]
    fn ownerOf(account: AccountNumber) -> Ownership {
        unimplemented!()
    }

    /// Whether a transaction that carries `claims` acts as the owner of
    /// `account`: it returns if the account is not held, has a key as
    /// its owner, and that key is among `claims` with the same 32 bytes
    /// of its checker's code hash and the same bytes of the key. It
    /// aborts otherwise, with the reason in words. `transact` asks it
    /// for `asOwner`, where it asks no auth service.
    #[action]
    fn ownerAuth(account: AccountNumber, claims: Vec<Claim>) {
        unimplemented!()
    }

    /// Sets the sender's auth service. The account's auth service
    /// decides whether it is sent, as for any action of the account;
    /// the account's owner sends it through `transact::asOwner`, and so
    /// takes the account back from an auth service that would refuse.
    ///
    /// The record the new auth service keeps for the account is in force
    /// from then on, whoever wrote it, and code the account runs can set
    /// the auth service again. So an owner that takes an account back
    /// writes that record and removes or replaces the code first, in the
    /// same transaction and each through `asOwner`. This action alone
    /// leaves the account to whoever wrote the record or gave the
    /// account its code.
    #[action]
    fn setAuthServ(authService: AccountNumber) {
        unimplemented!()
    }

    /// Records `sequence` as the account's last and returns who decides
    /// for it, as `decider` does (gofractally/psibase#2512). Only
    /// `transact` may call it.
    #[action]
    fn useTxSeq(account: AccountNumber, sequence: u32) -> AccountNumber {
        unimplemented!()
    }

    #[action]
    fn exists(name: AccountNumber) -> bool {
        unimplemented!()
    }

    #[action]
    fn getAccount(name: AccountNumber) -> Option<crate::services::accounts::Account> {
        unimplemented!()
    }

    /// The account's auth service: the service it chose to manage it,
    /// held or not. Whoever asks in order to have a question of
    /// authority answered asks `decider` instead.
    ///
    /// Aborts if the account does not exist.
    #[action]
    fn getAuthOf(account: AccountNumber) -> AccountNumber {
        unimplemented!()
    }

    /// Who decides what may be done as the account: its auth service,
    /// or `accounts` itself while the account is held (`HELD`). Every
    /// service that asks another account's auth service for a decision
    /// (`checkAuthSys`, `isAuthSys`, `isRejectSys`, `getDlgsSys`) asks
    /// the service this names.
    ///
    /// Aborts if the account does not exist.
    #[action]
    fn decider(account: AccountNumber) -> AccountNumber {
        unimplemented!()
    }

    #[action]
    fn incAuthSeq(name: AccountNumber) {
        unimplemented!()
    }

    /// Signs the sender out everywhere
    ///
    /// Moves the sender's own `authSequence` by one and says so to the
    /// account (the UI event every write of the number emits). A
    /// sign-in's token is held to the number, so every sign-in of the
    /// account made before this ends, on every node that has the block.
    /// Aborts if the sender is not an account.
    #[action]
    fn signOut() {
        unimplemented!()
    }

    /// Holds each account: sets `HELD` in its row and emits `froze`
    /// for each account that was not held. Nothing else of the row
    /// changes: the auth service and `authSequence` stay, so sign-ins
    /// made before go on reading. The sender must be `accounts`.
    ///
    /// Aborts if an account does not exist.
    #[action]
    fn freeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        unimplemented!()
    }

    /// Releases each account that is held: clears `HELD` and emits
    /// `unfroze`. The sender must be `accounts`.
    #[action]
    fn unfreeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        unimplemented!()
    }

    /// The auth interface, as `accounts` answers it for an account that
    /// is held (see `decider`): no. Asked by `transact`,
    /// which refuses the action on a no, it aborts with the reason in
    /// words; any other asker is answered `false`.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        unimplemented!()
    }

    /// Aborts: `accounts` is no account's auth service.
    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        unimplemented!()
    }

    /// Nobody stands behind a held account.
    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        unimplemented!()
    }

    /// No set of authorizers is enough for a held account.
    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    /// No set of rejecters decides for a held account either: what was
    /// staged as it waits for the release.
    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    #[event(history)]
    fn froze(account: AccountNumber, memo: Option<String>) {}

    #[event(history)]
    fn unfroze(account: AccountNumber, memo: Option<String>) {}

    /// The owner of `account` changed: `owner` is its owner from here
    /// on and `ownerSequence` the number of this change. `cause`:
    /// `OWNER_CREATED` or `OWNER_CLAIMED`. The service says the same to
    /// the account alone in a UI event of the same members
    /// (`OwnerChanged`, bit 4).
    #[event(history)]
    fn ownerChanged(account: AccountNumber, ownerSequence: u64, owner: Option<Owner>, cause: u8) {}
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
