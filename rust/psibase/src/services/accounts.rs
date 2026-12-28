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
}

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

    #[action]
    fn newNamed(name: String, authService: AccountNumber, mode: NewAccountMode) -> bool {
        unimplemented!()
    }

    #[action]
    fn setAuthServ(authService: AccountNumber) {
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
