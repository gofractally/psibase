#[allow(warnings)]
mod bindings;
mod errors;
use errors::ErrorType::*;
mod helpers;
use helpers::*;
mod types;

use trust::*;

// Other plugins
use bindings::host::client::api as Client;
use bindings::host::crypto::keyvault as HostCrypto;
use bindings::host::login::auth_svc as HostLogin;
use bindings::host::types::types as HostTypes;
use bindings::host::types::types::{Keypair, Pem};
use bindings::transact::plugin::api as Transact;

// Exported interfaces
use bindings::exports::auth_sig::plugin::{
    actions::Guest as Actions, api::Guest as Api, keyvault::Guest as KeyVault,
    queries::Guest as Queries, session::Guest as Session,
};
use bindings::exports::transact_hook_user_auth::{Guest as HookUserAuth, *};

// Services
use psibase::services::auth_sig::action_structs as MyService;

use psibase::fracpack::Pack;

use crate::errors::ErrorType;

psibase::define_trust! {
    descriptions {
        Low => "
            - Import keypairs
        ",
        Medium => "
            - Create new accounts
        ",
        High => "
            - Set the public key for your account
            - Sign transactions on your behalf

        Warning: This will grant the caller the ability to control how your account is authorized, including the capability to take control of your account! Make sure you completely trust the caller's legitimacy.
        ",
    }
    functions {
        None => [generate_unmanaged_keypair, pub_from_priv, to_der, sign_explicit, can_authorize, get_pubkey, get_accounts_with_key],
        Low => [import_key],
        Medium => [create_account],
        High => [set_key, sign],
    }
}

struct AuthSig;

fn pubkey_claim(account_name: &str) -> Result<Claim, Error> {
    Ok(Claim {
        verify_service: psibase::services::verify_sig::SERVICE.to_string(),
        raw_data: AuthSig::to_der(get_pubkey(account_name)?)?,
    })
}

impl HookUserAuth for AuthSig {
    fn on_user_auth_claim(account_name: String) -> Result<Option<Claim>, Error> {
        if !from_transact() {
            return Err(Unauthorized("on_user_auth_claim".to_string()).into());
        }

        Ok(Some(pubkey_claim(&account_name)?))
    }

    fn on_user_auth_proof(
        account_name: String,
        transaction_hash: Vec<u8>,
    ) -> Result<Option<Proof>, Error> {
        if !from_transact() {
            return Err(Unauthorized("get_proofs".to_string()).into());
        }

        let public_key = HostCrypto::to_der(&get_pubkey(&account_name)?)?;
        let signature = AuthSig::sign(transaction_hash, public_key)?;
        Ok(Some(Proof { signature }))
    }
}

impl Session for AuthSig {
    fn add_account(account_name: String, private_key: Pem) -> Result<(), HostTypes::Error> {
        if Client::get_sender() != "host" {
            return Err(Unauthorized("session::add_account".to_string()).into());
        }

        if !Self::can_authorize(private_key.clone(), account_name.clone()) {
            return Err(AuthorizationFailed(account_name).into());
        }
        HostCrypto::import_key(&private_key)?;
        HostLogin::add_account(&account_name)
    }

    fn login(account_name: String) -> Result<(), HostTypes::Error> {
        if Client::get_sender() != "host" {
            return Err(Unauthorized("session::login".to_string()).into());
        }

        // Only for minting the query token; transactions still take the user
        // claim from hook-user-auth.
        HostLogin::login(&account_name, Some(&pubkey_claim(&account_name)?))
    }
}

impl KeyVault for AuthSig {
    fn generate_unmanaged_keypair() -> Result<Keypair, HostTypes::Error> {
        assert_authorized(FunctionName::generate_unmanaged_keypair)?;
        HostCrypto::generate_unmanaged_keypair()
    }

    fn pub_from_priv(private_key: Pem) -> Result<Pem, HostTypes::Error> {
        assert_authorized(FunctionName::pub_from_priv)?;
        HostCrypto::pub_from_priv(&private_key)
    }

    fn to_der(key: Pem) -> Result<Vec<u8>, HostTypes::Error> {
        assert_authorized(FunctionName::to_der)?;
        HostCrypto::to_der(&key)
    }

    fn sign_explicit(
        hashed_message: Vec<u8>,
        private_key: Vec<u8>,
    ) -> Result<Vec<u8>, HostTypes::Error> {
        assert_authorized(FunctionName::sign_explicit)?;
        HostCrypto::sign_explicit(&hashed_message, &private_key)
    }

    fn sign(hashed_message: Vec<u8>, public_key: Vec<u8>) -> Result<Vec<u8>, HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::sign, vec!["transact".into()])?;
        HostCrypto::sign(&hashed_message, &public_key)
    }

    fn import_key(private_key: Pem) -> Result<Pem, HostTypes::Error> {
        assert_authorized_with_whitelist(
            FunctionName::import_key,
            vec![
                "host".into(),
                "x-admin".into(),
                "invite".into(),
                "namemarket".into(),
                "homepage".into(),
            ],
        )?;
        HostCrypto::import_key(&private_key)
    }
}

impl Actions for AuthSig {
    fn set_key(public_key: Pem) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(
            FunctionName::set_key,
            vec!["host".into(), "namemarket".into(), "homepage".into()],
        )?;

        Transact::add_action_to_transaction(
            MyService::setKey::ACTION_NAME,
            &MyService::setKey {
                key: AuthSig::to_der(public_key)?.into(),
            }
            .packed(),
        )?;

        Ok(())
    }

    fn create_account(new_account_name: String) -> Result<String, HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::create_account, vec!["host".into()])?;

        let name = psibase::AccountNumber::from_exact(&new_account_name)
            .map_err(|_| ErrorType::InvalidAccountName(&new_account_name))?;

        let keypair = HostCrypto::generate_unmanaged_keypair()?;
        let key = HostCrypto::to_der(&keypair.public_key)?;

        Transact::add_action_to_transaction(
            MyService::newAccount::ACTION_NAME,
            &MyService::newAccount {
                name,
                key: key.into(),
            }
            .packed(),
        )?;

        Ok(keypair.private_key)
    }
}

impl Api for AuthSig {
    fn can_authorize(private_key: Pem, account_name: String) -> bool {
        if let Err(e) = assert_authorized(FunctionName::can_authorize) {
            panic!("Auth failure: {}", e.message);
        }

        let Ok(specified_pubkey) =
            Self::pub_from_priv(private_key).and_then(|key| HostCrypto::to_der(&key))
        else {
            println!("Failed to convert specified private key to public key.");
            return false;
        };
        let Ok(actual_pubkey) = get_pubkey(&account_name).and_then(|key| HostCrypto::to_der(&key))
        else {
            println!("Failed to retrieve public key for specified account");
            return false;
        };

        specified_pubkey == actual_pubkey
    }
}

impl Queries for AuthSig {
    fn get_pubkey(account: String) -> Result<Option<Pem>, HostTypes::Error> {
        assert_authorized(FunctionName::get_pubkey)?;
        find_pubkey(&account)
    }

    fn get_accounts_with_key(public_key: Pem) -> Result<Vec<String>, HostTypes::Error> {
        assert_authorized(FunctionName::get_accounts_with_key)?;
        helpers::get_accounts_with_key(&public_key)
    }
}

bindings::export!(AuthSig with_types_in bindings);
