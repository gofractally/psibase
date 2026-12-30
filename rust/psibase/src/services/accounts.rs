#![allow(non_snake_case)]

use crate::AccountNumber;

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
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
