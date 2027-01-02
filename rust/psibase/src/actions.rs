use crate::services::{accounts, auth_delegate, auth_sig, http_server, producers, setcode};
use crate::{
    account_raw, method_raw, AccountName, AccountNumber, Action, AnyPublicKey, MethodNumber,
    ServiceWrapper,
};

macro_rules! account {
    ($name:expr) => {
        AccountNumber::new(account_raw!($name))
    };
}

pub fn preapprove_action(sender: AccountNumber, account: AccountNumber) -> Option<Action> {
    if account.is_subaccount() {
        Some(accounts::Wrapper::pack_from(account.base()).preapproveAcc(account))
    } else if sender == producers::ROOT {
        Some(accounts::Wrapper::pack().preapproveAcc(account))
    } else {
        None
    }
}

pub fn new_account_action(sender: AccountNumber, account: impl Into<AccountName>) -> Action {
    create_account_action(
        sender,
        account.into(),
        account!("auth-any"),
        accounts::NewAccountMode::KeepExisting,
    )
}

pub(crate) fn create_account_action(
    sender: AccountNumber,
    account: AccountName,
    auth: AccountNumber,
    mode: accounts::NewAccountMode,
) -> Action {
    let service = accounts::Wrapper::pack_from(sender);
    match account.registration_spelling() {
        Some(name) => service.newNamed(name, auth, mode),
        None => service.newAccount(account.number(), auth, mode),
    }
}

/// The one key of a caller that has a single key, as auth-sig takes it: it
/// is used as both the owner and the active key (sequence value 0), which
/// gives an account that the one key controls completely.
fn single_key(key: &AnyPublicKey) -> auth_sig::KeySpec {
    if crate::verified_key_type(key.key.service).is_none() {
        panic!("unknown verify service {}", key.key.service)
    }
    auth_sig::KeySpec {
        key: key.key.rawData.to_vec().into(),
        seq: 0,
        // Named only when it is not the default for the key's type
        verifier: (!key.has_default_verifier()).then_some(key.key.service),
    }
}

/// Creates `account` with `key` as its owner and its active key, and names
/// `sender` as its recovery partner.
pub fn new_account_key_action(
    sender: AccountNumber,
    account: impl Into<AccountName>,
    key: &AnyPublicKey,
) -> Action {
    let service = auth_sig::Wrapper::pack_from(sender);
    let account = account.into();
    match account.registration_spelling() {
        Some(name) => service.newNamed(name, single_key(key), single_key(key), Some(sender)),
        None => service.newAccount(
            account.number(),
            single_key(key),
            single_key(key),
            Some(sender),
        ),
    }
}

pub fn new_account_owned_action(
    sender: AccountNumber,
    account: impl Into<AccountName>,
    owner: AccountNumber,
) -> Action {
    new_account_owned_action_with_mode(
        sender,
        account.into(),
        owner,
        accounts::NewAccountMode::MatchExisting,
    )
}

pub fn new_account_owned_action_with_mode(
    sender: AccountNumber,
    account: AccountName,
    owner: AccountNumber,
    mode: accounts::NewAccountMode,
) -> Action {
    let service = auth_delegate::Wrapper::pack_from(sender);
    match account.registration_spelling() {
        Some(name) => service.newNamed(name, owner, mode),
        None => service.newAccount(account.number(), owner, mode),
    }
}

/// Stores `key` as the owner and the active key of `account`, which must
/// not be using auth-sig yet. An account that already uses auth-sig changes
/// its keys with auth-sig's setActive and requestOwnerChange.
pub fn set_key_action(account: AccountNumber, key: &AnyPublicKey) -> Action {
    auth_sig::Wrapper::pack_from(account).setKeys(single_key(key), single_key(key))
}

pub fn set_owner_action(account: AccountNumber, owner: AccountNumber) -> Action {
    auth_delegate::Wrapper::pack_from(account).setOwner(owner)
}

pub fn set_auth_service_action(account: AccountNumber, auth_service: AccountNumber) -> Action {
    accounts::Wrapper::pack_from(account).setAuthServ(auth_service)
}

/// `setCode` of `account` with the module `wasm` as it was built: the
/// module is compressed here and its length stated. (A package holds its
/// modules as they were built: whoever forms the upload compresses.)
/// Sent by [`crate::code_sender`]: `setcode` takes a sub-account's code
/// from its primary account.
pub fn set_code_action(account: AccountNumber, wasm: Vec<u8>) -> Action {
    let inflated_size = u32::try_from(wasm.len()).expect("a module is under 4 GiB");
    setcode::Wrapper::pack_from(crate::code_sender(account)).setCode(
        account,
        0,
        0,
        inflated_size,
        crate::compress_code(&wasm).into(),
    )
}

/// `setCode` of `account` that removes its code: no bytes, and no size.
/// Sent by [`crate::code_sender`], as [`set_code_action`] is.
pub fn remove_code_action(account: AccountNumber) -> Action {
    setcode::Wrapper::pack_from(crate::code_sender(account)).setCode(
        account,
        0,
        0,
        0,
        Vec::new().into(),
    )
}

pub fn reg_server(service: AccountNumber, server_service: AccountNumber) -> Action {
    http_server::Wrapper::pack_from(service).registerServer(server_service)
}

/// The one action of a sign-in. `nonce` is any number that two sign-ins
/// of one account made within the same second do not share (a sign-in is
/// accepted once, and its expiration is a whole second): the fraction of
/// the second it is made in, or a count.
pub fn login_action(
    user: AccountNumber,
    app: AccountNumber,
    root_host: &str,
    nonce: u32,
) -> Action {
    Action {
        sender: user,
        service: app,
        method: MethodNumber::new(method_raw!("loginSys")),
        rawData: psio::to_pssz(&(root_host, nonce)).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_preserves_the_full_name_and_inherits_it_for_subaccounts() {
        let sender = producers::ROOT;
        let primary: AccountName = "abcdefghijklmnopqrstuvwx".parse().unwrap();
        let child: AccountName = "abcdefghijklmnopqrstuvwx+255".parse().unwrap();
        assert_eq!(primary.to_string(), "abcdefghijklmnopqrstuvwx");
        assert_eq!(child.to_string(), "abcdefghijklmnopqrstuvwx+255");
        assert!(primary.number().to_string().parse::<AccountName>().is_err());
        assert!("".parse::<AccountName>().is_err());
        assert_eq!(
            new_account_action(sender, primary),
            accounts::Wrapper::pack_from(sender).newNamed(
                primary.to_string(),
                account!("auth-any"),
                accounts::NewAccountMode::KeepExisting
            )
        );
        let key = AnyPublicKey {
            key: crate::ClaimKey {
                service: crate::KeyType::Secp256r1.verifier(),
                rawData: vec![1, 2, 3].into(),
            },
        };
        assert_eq!(
            new_account_key_action(sender, primary, &key),
            auth_sig::Wrapper::pack_from(sender).newNamed(
                primary.to_string(),
                single_key(&key),
                single_key(&key),
                Some(sender)
            )
        );
        assert_eq!(
            new_account_owned_action(sender, child, sender),
            auth_delegate::Wrapper::pack_from(sender).newAccount(
                child.number(),
                sender,
                accounts::NewAccountMode::MatchExisting
            )
        );
        assert_eq!(
            new_account_action(sender, "alice".parse::<AccountName>().unwrap()),
            new_account_action(sender, account!("alice"))
        );
    }

    #[test]
    fn the_code_of_an_account_is_set_and_removed_by_its_primarys_send() {
        use setcode::action_structs::setCode;
        let primary = account!("app");
        let sub: AccountNumber = "app+1".parse().unwrap();
        let sender_and_account = |action: Action| {
            let set = psio::from_pssz::<setCode>(&action.rawData).unwrap();
            (action.sender, set.service, set.code.is_empty())
        };
        for account in [primary, sub] {
            assert_eq!(
                sender_and_account(set_code_action(account, vec![0])),
                (primary, account, false)
            );
            assert_eq!(
                sender_and_account(remove_code_action(account)),
                (primary, account, true)
            );
        }
    }
}
