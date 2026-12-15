#![allow(non_snake_case)]

use crate::AccountNumber;

/// The fewest characters of a name anybody may register without buying it.
pub const MIN_ALLOWED_ACCOUNT_LENGTH: u8 = 4;

/// The prefix of the names kept for infrastructure providers: neither free
/// nor for sale.
pub const RESERVED_PREFIX: &str = "x-";

/// Whether `name` (a primary account's spelling) may be registered by
/// anybody without buying it: at least `MIN_ALLOWED_ACCOUNT_LENGTH`
/// characters with at least one digit among them, and not a reserved
/// name. Every other name is sold at the name market (`namemarket`).
///
/// The one statement of the rule: the accounts service refuses by it, the
/// name market sells by it, and a page asks the market (`quote`).
pub fn is_free_account_name(name: &str) -> bool {
    crate::is_account_name(name)
        && !name.starts_with(RESERVED_PREFIX)
        && name.len() >= MIN_ALLOWED_ACCOUNT_LENGTH as usize
        && name.bytes().any(|c| c.is_ascii_digit())
}

/// Whether `name` is sold at the name market: a name that is not free and
/// not reserved.
pub fn is_premium_account_name(name: &str) -> bool {
    crate::is_account_name(name)
        && !name.starts_with(RESERVED_PREFIX)
        && !is_free_account_name(name)
}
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
fn free_names_have_four_characters_and_a_digit() {
    for free in [
        "abc1",
        "1abc",
        "alice1",
        "a-b-1",
        "0000",
        "abcdefghijklmnopqrstuvw1",
    ] {
        assert!(is_free_account_name(free), "{free}");
        assert!(!is_premium_account_name(free), "{free}");
    }
    for premium in [
        "a",
        "ab1",
        "alice",
        "abcdefgh",
        "a-b-c-d",
        "abcdefghijklmnopqrstuvwx",
    ] {
        assert!(!is_free_account_name(premium), "{premium}");
        assert!(is_premium_account_name(premium), "{premium}");
    }
    // Neither: reserved names, and text that is no account name.
    for neither in [
        "x-admin", "x-1234", "", "Alice1", "a--b1", "-abc1", "abc1+1",
    ] {
        assert!(!is_free_account_name(neither), "{neither}");
        assert!(!is_premium_account_name(neither), "{neither}");
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
