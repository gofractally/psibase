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

/// THE SERVICE'S UI EVENTS (gofractally/psibase#2593): declarations only.
/// The service emits a value and a client plugin decodes the same value
/// (C++ `SystemService::AccountsUi`, `services/system/AccountsUi.hpp`: the
/// same numbers and the same bytes).
///
/// Each is sent to the accounts named below and to nobody else; none is
/// public. Each is emitted after the rows it reports were written, once for
/// each time the action succeeds.
#[crate::ui_events(psibase_mod = "crate")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountsUi {
    /// `account` was made, with `manager` as its manager and no owner row
    /// (`newAccount` that returned true). Sent to the account and to the
    /// sender of `newAccount`.
    #[bit(0)]
    Created {
        account: AccountNumber,
        manager: AccountNumber,
    },
    /// The manager of `account` is now `manager` (`setManager`; `freeze`,
    /// which makes it `auth-none`; `unfreeze`, which restores it). Sent to
    /// the account.
    #[bit(1)]
    ManagerSet {
        account: AccountNumber,
        manager: AccountNumber,
    },
    /// The owner row of `account` now names `owner`; none: the account has
    /// no owner row, its manager is its owner (`setOwner`; `freeze`, where
    /// it removes the row; `unfreeze`, where it restores it). Sent to the
    /// account.
    #[bit(2)]
    OwnerSet {
        account: AccountNumber,
        owner: Option<AccountNumber>,
    },
}

#[crate::service(name = "accounts", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::*;
    use crate::AccountNumber;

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

    /// Sets the sender's manager: the auth service asked first for its
    /// routine actions (gofractally/psibase#2593). An owner-level action.
    #[action]
    fn setManager(authService: AccountNumber) {
        unimplemented!()
    }

    /// Sets the sender's owner: the auth service that alone is asked for
    /// its owner-level actions, and for any other its manager refuses
    /// (gofractally/psibase#2593). An owner-level action.
    #[action]
    fn setOwner(authService: AccountNumber) {
        unimplemented!()
    }

    /// Records `sequence` as the account's last and returns its auth
    /// service (gofractally/psibase#2512). Only `transact` may call it.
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

    #[action]
    fn getAuthOf(account: AccountNumber) -> AccountNumber {
        unimplemented!()
    }

    /// The account's owner: the auth service of its owner row, or its
    /// manager if it has none
    #[action]
    fn getOwnerOf(account: AccountNumber) -> AccountNumber {
        unimplemented!()
    }

    /// The owner the account set: the auth service of its owner row; none
    /// if it has no owner row
    #[action]
    fn getOwnerRow(account: AccountNumber) -> Option<AccountNumber> {
        unimplemented!()
    }

    #[action]
    fn incAuthSeq(name: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn freeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        unimplemented!()
    }

    #[action]
    fn unfreeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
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
