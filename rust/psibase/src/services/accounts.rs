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
    /// A name encoded as 24 padded base-38 digits. Of a primary account:
    /// the name it was registered with. Of a sub-account: its own name,
    /// the label its primary gave it (`setSubName`), and 0 while it has
    /// none. A sub-account's row does not hold its primary's name: that
    /// is in the primary's row.
    pub fullName: u128,
    /// Bit 0 ([`HELD`]): the account is held by administration. Bit 1
    /// ([`ACTS_AS_PRIMARY`]): the sub-account acts as its primary
    /// account. The other bits are reserved and 0.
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

/// The bit of [`Account::state`] that says a sub-account acts as its
/// primary account. No action of the service sets it yet. What is kept of
/// it already: a hold and its release leave it as it is, as naming the
/// sub-account, `signOut` and `incAuthSeq` do; a new auth service
/// (`setAuthServ`) and a change of the account's own code (`codeChanged`)
/// clear it, in the write that moves `authSequence`, so that whoever set
/// it has to set it again for what the account then is.
pub const ACTS_AS_PRIMARY: u8 = 2;

impl Account {
    /// What `fullName` holds, as text: a primary account's registered
    /// name; a sub-account's label, empty while it has none.
    pub fn own_name(&self) -> String {
        crate::unpack_account_name(self.fullName)
    }

    /// THE NAME THE ACCOUNT'S NUMBER IS WRITTEN AS: a primary account's
    /// registered name, and for a sub-account its primary's name and `+N`.
    /// Read back as an account it is this account's number, whatever label
    /// a sub-account has. `primary` is the row of the account's primary
    /// account; for a primary account that is the row itself.
    pub fn numbered_name(&self, primary: &Account) -> String {
        let mut name = crate::unpack_account_name(primary.fullName);
        if self.accountNum.is_subaccount() {
            name.push('+');
            name.push_str(&self.accountNum.subaccount().to_string());
        }
        name
    }

    /// HOW THE ACCOUNT IS SHOWN TO A PERSON: a sub-account that has a
    /// label as its primary's name, `/` and the label; every other account
    /// by [`Self::numbered_name`]. A label is the primary's to change, so
    /// this text is for reading only: it is no account's number, and
    /// nothing is authorised by it. `primary`: as there.
    pub fn display_name(&self, primary: &Account) -> String {
        if self.accountNum.is_subaccount() && self.fullName != 0 {
            let mut name = crate::unpack_account_name(primary.fullName);
            name.push('/');
            name.push_str(&self.own_name());
            name
        } else {
            self.numbered_name(primary)
        }
    }
}

/// [`Account::numbered_name`] of an account, asked of `accounts`: the
/// account's row, and its primary's where it is a sub-account. None where
/// one of them is not there. For a service; two calls at most.
pub fn numbered_name(account: AccountNumber) -> Option<String> {
    use crate::ServiceWrapper;
    let row = Wrapper::call().getAccount(account)?;
    if account.is_subaccount() {
        let primary = Wrapper::call().getAccount(account.base())?;
        Some(row.numbered_name(&primary))
    } else {
        Some(row.numbered_name(&row))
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

    /// Moves `name`'s `authSequence` by one where the sender is the
    /// account's auth service; any other sender, or no such account, and
    /// nothing is done. Aborts (`auth sequence exhausted`) where the
    /// number is at its end: it is never wrapped, here or at any other
    /// move of it.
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

    /// Gives the sub-account `child` the name `label`, in place of the one
    /// it has; the empty label leaves it with none. The sender is the
    /// sub-account's primary account. A label is a name as an account's
    /// is (1 to 24 of `a` to `z`, `0` to `9` and `-`; no `-` first, last
    /// or twice in a row), and no two sub-accounts of one primary have
    /// the same.
    ///
    /// Only the name changes: the sub-account's number, its auth service,
    /// its `authSequence` and its `state` stay, so whatever was signed
    /// for it stands, and the label it had is free at once. The label it
    /// already has writes nothing.
    ///
    /// Aborts, in this order: `expected subaccount`; `only primary may
    /// manage subaccount`; `unknown primary account`; `unknown
    /// subaccount`; `invalid subaccount label`; `invalid subaccount
    /// index` (the row and the label index do not agree); `subaccount
    /// label already exists`.
    #[action]
    fn setSubName(child: AccountNumber, label: String) {
        unimplemented!()
    }

    /// The sub-account of `parent` that has the name `label`, or none
    /// (none also where `parent` is not an account).
    ///
    /// Aborts: `expected primary account` (`parent` is a sub-account, or
    /// no account's number); `invalid subaccount label`; `invalid
    /// subaccount index` (the label index names a sub-account that has no
    /// row, or another label).
    #[action]
    fn getSub(parent: AccountNumber, label: String) -> Option<AccountNumber> {
        unimplemented!()
    }

    /// `setcode` says that the code `account` runs changed: other code,
    /// its first, or none any more. The account's `authSequence` moves by
    /// one, as at every change of who the account is, and its
    /// `ACTS_AS_PRIMARY` bit is cleared; the account is told (the UI
    /// event of every move of the number). Only that account's row is
    /// written: no account that names it as its auth service is
    /// touched. An account that has no row (a service of a chain's
    /// first block, before `init`) has no number to move, and nothing is
    /// done.
    ///
    /// Aborts: `only setcode may report code changes`; `auth sequence
    /// exhausted`.
    #[action]
    fn codeChanged(account: AccountNumber) {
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
