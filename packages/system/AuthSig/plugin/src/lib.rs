use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
mod errors;
use errors::ErrorType::*;
mod helpers;
use helpers::*;
mod keys;
mod signer;
mod types;

use trust::*;

// Other plugins
use bindings::host::crypto::keyvault as HostCrypto;
use bindings::host::types::types as HostTypes;
use bindings::host::types::types::{Claim, Keypair, Pem};
use bindings::transact::plugin::api as Transact;

// Exported interfaces
use bindings::exports::auth_sig::plugin::{
    actions::Guest as Actions,
    api::Guest as Api,
    keyvault::Guest as KeyVault,
    partner::Guest as Partner,
    queries::{AccountStatus, Guest as Queries, KeyInfo, PendingChange, RecoveryRequest},
};
use bindings::exports::transact_hook_user_auth::{Guest as HookUserAuth, *};

// Services
use psibase::services::auth_sig::action_structs as MyService;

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
            - Act as the recovery partner of accounts you created: confirm or reject their pending changes, end their pauses, and release their freezes

        Warning: This will grant the caller the ability to control how your account is authorized, including the capability to take control of your account! Make sure you completely trust the caller's legitimacy.
        ",
    }
    functions {
        None => [generate_unmanaged_keypair, pub_from_priv, to_der, sign_explicit, can_authorize, get_pubkey, get_accounts_with_key, get_status],
        Low => [import_key],
        Medium => [create_account],
        High => [set_key, sign, confirm, reject, end_pause, unfreeze, reject_recovery, get_partner_accounts, get_partner_requests],
    }
}

struct AuthSig;

/// The reads of `signer`, as this plugin makes them.
struct Chain;

impl signer::Keys for Chain {
    type Error = Error;

    fn key_record(&mut self, account: &str) -> Result<(String, String), Error> {
        let record = get_key_record(account)?;
        Ok((record.key, record.verifier))
    }

    fn claim_der(&mut self, key: String) -> Result<Vec<u8>, Error> {
        AuthSig::to_der(key)
    }

    fn proof_der(&mut self, key: String) -> Result<Vec<u8>, Error> {
        HostCrypto::to_der(&key)
    }
}

impl HookUserAuth for AuthSig {
    fn on_user_auth_claim(account_name: String) -> Result<Option<Claim>, Error> {
        if !from_transact() {
            return Err(Unauthorized("on_user_auth_claim".to_string()).into());
        }

        let (verify_service, raw_data) = signer::claim_of(&mut Chain, &account_name)?;
        Ok(Some(Claim {
            verify_service,
            raw_data,
        }))
    }

    // Who is given a proof, of whose key, over which hash: `helpers::proof_of`.
    // For the transact plugin, as it was: the key is the claim's, which it
    // hands back, and the account's key record is not read a second time
    // (see `signer`).
    fn on_user_auth_proof(
        account_name: String,
        transaction_hash: Vec<u8>,
        claim: Option<Claim>,
    ) -> Result<Option<Proof>, Error> {
        let claim_key = claim.map(|claim| claim.raw_data);
        match proof_of(&mut Chain, &account_name, transaction_hash, claim_key) {
            Ok(signature) => Ok(Some(Proof { signature })),
            Err(NoProof::Refused) => Err(Unauthorized("get_proofs".to_string()).into()),
            Err(NoProof::Failed(error)) => Err(error),
        }
    }
}

impl ProofHost for Chain {
    fn sender(&mut self) -> String {
        bindings::host::client::api::get_sender()
    }

    fn signed_in(&mut self) -> Option<String> {
        bindings::host::accounts::api::get_current_user()
    }

    fn sign_for_transact(&mut self, hash: Vec<u8>, public_key: Vec<u8>) -> Result<Vec<u8>, Error> {
        AuthSig::sign(hash, public_key)
    }

    // Straight to the host's key store, where the transact plugin's ask goes
    // through `AuthSig::sign`: that one lets only the transact plugin through
    // and would put the trust question to the person for this caller.
    // NEITHER ROAD IS REACHED BUT THROUGH `helpers::proof_of`.
    fn sign_for_member(&mut self, hash: Vec<u8>, public_key: Vec<u8>) -> Result<Vec<u8>, Error> {
        HostCrypto::sign(&hash, &public_key)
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
        assert_authorized_with_whitelist(FunctionName::sign, sign_unasked())?;
        HostCrypto::sign(&hashed_message, &public_key)
    }

    fn import_key(private_key: Pem) -> Result<Pem, HostTypes::Error> {
        assert_authorized_with_whitelist(
            FunctionName::import_key,
            vec!["host".into(), "x-admin".into(), "invite".into()],
        )?;
        HostCrypto::import_key(&private_key)
    }
}

impl Actions for AuthSig {
    fn set_key(public_key: Pem) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::set_key, vec!["host".into()])?;

        // This plugin holds one key per account: it is both the owner and
        // the active key. This stores it for an account that does not use
        // auth-sig yet. An account that does is refused by the service: its
        // keys change through setActive and requestOwnerChange, which this
        // plugin does not offer yet.
        let spec = psibase::services::auth_sig::KeySpec::of(AuthSig::to_der(public_key)?.into());
        Transact::add_action_to_transaction(
            <MyService::setKeys as psio::interface::Method>::NAME,
            &psio::to_pssz(&MyService::setKeys {
                owner: spec.clone(),
                active: spec,
            }),
        )?;

        Ok(())
    }

    fn create_account(new_account_name: String) -> Result<String, HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::create_account, vec!["host".into()])?;

        let keypair = HostCrypto::generate_unmanaged_keypair()?;
        let key = HostCrypto::to_der(&keypair.public_key)?;

        // One key: it is both the owner and the active key.
        let spec = psibase::services::auth_sig::KeySpec::of(key.into());
        add_creation(&new_account_name, spec.clone(), spec)?;

        Ok(keypair.private_key)
    }

    fn create_account_with(
        name: String,
        owner_key: String,
        owner_seq: u64,
        active_key: String,
        active_seq: u64,
    ) -> Result<(), HostTypes::Error> {
        // The trusted sign-in page and the host's own plugins, and nobody else.
        let sender = bindings::host::client::api::get_sender();
        if sender != "supervisor" && sender != "host" {
            return Err(Unauthorized("create-account-with".to_string()).into());
        }
        add_creation(
            &name,
            key_spec(&owner_key, owner_seq)?,
            key_spec(&active_key, active_seq)?,
        )?;
        // On a network that bills, an account with no fuel can send nothing:
        // whoever creates it gives it enough to act, in the same transaction.
        // (Nothing happens while billing is off; if the creator cannot pay,
        // this fails and no account is made.)
        bindings::virtual_server::plugin::billing::fuel_new_account(&name)
    }
}

/// No recovery partner: the plugin is not told which account sends the
/// transaction. The account names one with `requestPartnerChange`.
fn add_creation(
    name: &str,
    owner: psibase::services::auth_sig::KeySpec,
    active: psibase::services::auth_sig::KeySpec,
) -> Result<(), HostTypes::Error> {
    if !psibase::is_account_name(name) {
        return Err(ErrorType::InvalidAccountName(name).into());
    }
    let id = account_number(name)?;
    if id.is_hashed() {
        Transact::add_action_to_transaction(
            <MyService::newNamed as psio::interface::Method>::NAME,
            &psio::to_pssz(&MyService::newNamed {
                name: name.to_owned(),
                owner,
                active,
                partner: None,
            }),
        )
    } else {
        Transact::add_action_to_transaction(
            <MyService::newAccount as psio::interface::Method>::NAME,
            &psio::to_pssz(&MyService::newAccount {
                name: id,
                owner,
                active,
                partner: None,
            }),
        )
    }
}

/// A DER SubjectPublicKeyInfo written as hex
fn key_spec(hex: &str, seq: u64) -> Result<psibase::services::auth_sig::KeySpec, HostTypes::Error> {
    let is_hex = hex.len() % 2 == 0 && hex.bytes().all(|b| b.is_ascii_hexdigit());
    if !is_hex {
        return Err(CryptoError("public key is not hex".to_string()).into());
    }
    let der: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    if psibase::verifier_for(&der).is_none() {
        return Err(CryptoError("unsupported public key".to_string()).into());
    }
    Ok(psibase::services::auth_sig::KeySpec {
        key: der.into(),
        seq,
        verifier: None,
    })
}

fn account_number(name: &str) -> Result<psibase::AccountNumber, HostTypes::Error> {
    Ok(
        psibase::AccountNumber::from_exact(name)
            .map_err(|_| ErrorType::InvalidAccountName(name))?,
    )
}

/// Only this plugin's own app may call.
fn partner_callers() -> Vec<String> {
    vec!["auth-sig".into()]
}

impl Partner for AuthSig {
    fn confirm(account: String) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::confirm, partner_callers())?;
        Transact::add_action_to_transaction(
            <MyService::confirm as psio::interface::Method>::NAME,
            &psio::to_pssz(&MyService::confirm {
                account: account_number(&account)?,
            }),
        )
    }

    fn reject(account: String) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::reject, partner_callers())?;
        Transact::add_action_to_transaction(
            <MyService::reject as psio::interface::Method>::NAME,
            &psio::to_pssz(&MyService::reject {
                account: account_number(&account)?,
            }),
        )
    }

    fn end_pause(account: String) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::end_pause, partner_callers())?;
        Transact::add_action_to_transaction(
            <MyService::endPause as psio::interface::Method>::NAME,
            &psio::to_pssz(&MyService::endPause {
                account: account_number(&account)?,
            }),
        )
    }

    fn unfreeze(account: String, request_id: u32) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::unfreeze, partner_callers())?;
        Transact::add_action_to_transaction(
            <MyService::unfreeze as psio::interface::Method>::NAME,
            &psio::to_pssz(&MyService::unfreeze {
                account: account_number(&account)?,
                requestId: request_id,
            }),
        )
    }

    fn reject_recovery(account: String, request_id: u32) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::reject_recovery, partner_callers())?;
        Transact::add_action_to_transaction(
            <MyService::rejectRecovery as psio::interface::Method>::NAME,
            &psio::to_pssz(&MyService::rejectRecovery {
                account: account_number(&account)?,
                requestId: request_id,
            }),
        )
    }
}

impl Api for AuthSig {
    fn can_authorize(private_key: Pem, account_name: String) -> bool {
        if let Err(e) = assert_authorized(FunctionName::can_authorize) {
            panic!("Auth failure: {}", e.message);
        }

        let Ok(specified_pubkey) = Self::pub_from_priv(private_key) else {
            println!("Failed to convert specified private key to public key.");
            return false;
        };
        let Ok(actual_pubkey) = get_pubkey(&account_name) else {
            println!("Failed to retrieve public key for specified account");
            return false;
        };

        // The on-chain key may hold a compressed point; the derived one never does.
        keys::same_key(&specified_pubkey, &actual_pubkey)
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

    fn get_status(account: String) -> Result<Option<AccountStatus>, HostTypes::Error> {
        assert_authorized(FunctionName::get_status)?;
        Ok(helpers::get_status(&account)?.map(Into::into))
    }

    fn get_partner_accounts(partner: String) -> Result<Vec<AccountStatus>, HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::get_partner_accounts, partner_callers())?;
        Ok(helpers::get_partner_list("accountsByPartner", &partner)?
            .into_iter()
            .map(Into::into)
            .collect())
    }

    fn get_partner_requests(partner: String) -> Result<Vec<AccountStatus>, HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::get_partner_requests, partner_callers())?;
        Ok(helpers::get_partner_list("requestsForPartner", &partner)?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

impl From<types::StatusKey> for KeyInfo {
    fn from(k: types::StatusKey) -> Self {
        KeyInfo {
            key: k.key,
            verifier: k.verifier,
            seq: k.seq,
        }
    }
}

impl From<types::Status> for AccountStatus {
    fn from(s: types::Status) -> Self {
        AccountStatus {
            account: s.account,
            owner: s.owner.into(),
            active: s.active.into(),
            partner: s.partner.filter(|p| !p.is_empty()),
            pause_seconds: s.pauseSeconds,
            freeze_seconds: s.freezeSeconds,
            state: s.state.to_lowercase(),
            state_since: s.stateSince,
            state_until: s.stateUntil,
            pending: s.pending.map(|p| PendingChange {
                kind: p.kind,
                owner: p.owner.map(Into::into),
                partner: p.partner.filter(|p| !p.is_empty()),
                pause_seconds: p.pauseSeconds,
                freeze_seconds: p.freezeSeconds,
                requested: p.requested,
            }),
            recovery_requests: s
                .recoveryRequests
                .into_iter()
                .map(|r| RecoveryRequest {
                    id: r.id,
                    owner: r.owner.into(),
                    active: r.active.into(),
                    time: r.time,
                })
                .collect(),
        }
    }
}

// THE AUTH PLUGIN CONTRACT (supervisor:roles): what a send that unwinds to
// an account under auth-sig ends with. The account is the bottom of every
// stack: its own key signs, and nothing is asked on a page.
mod roles {
    pub use crate::bindings::exports::supervisor::roles::roles_hook_auth::Guest;
    pub use crate::bindings::host::types::types::Claim;
    pub use crate::bindings::supervisor::roles::types::{
        Action, KeySet, Level, Rendered, Working, WorkingState, WrapAnswer,
    };
}

/// What one of auth-sig's own actions says, in at most 60 characters.
fn own_headline(method: &str) -> String {
    match method {
        "setActive" => "Replace the sign-in key",
        "setKeys" => "Set the owner key and the sign-in key",
        "requestOwnerChange" => "Ask for a new owner key (after the wait)",
        "requestPartnerChange" => "Ask for another recovery partner (after the wait)",
        "requestDelays" => "Ask for other wait lengths (after the wait)",
        "pause" => "Pause the account",
        "freeze" => "Freeze the account",
        "proposeRecovery" => "Ask the recovery partner for new keys",
        "confirm" => "Confirm an account's pending change, as its partner",
        "reject" => "Reject an account's pending change, as its partner",
        "endPause" => "End an account's pause, as its partner",
        "unfreeze" | "unfreezeWith" => "Release a frozen account, as its partner",
        "rejectRecovery" => "Drop an account's recovery request, as its partner",
        "newAccount" => "Create an account",
        "refresh" => "Read an account's state again",
        _ => return format!("auth-sig · {}", method.chars().take(40).collect::<String>()),
    }
    .to_string()
}

impl roles::Guest for AuthSig {
    fn wrap(
        account: String,
        _parent: Option<String>,
        _actions: Vec<roles::Action>,
        _said: Option<Vec<u8>>,
    ) -> Result<roles::WrapAnswer, HostTypes::Error> {
        // Its answer is taken as the account's: only the host asks.
        if bindings::host::client::api::get_sender() != "home" {
            return Err(Unauthorized("wrap".to_string()).into());
        }
        // The account's sign-in key, with the verifier it stored: 1 of 1.
        let record = get_key_record(&account)?;
        Ok(roles::WrapAnswer::Keys(roles::KeySet {
            keys: vec![roles::Claim {
                verify_service: record.verifier,
                raw_data: HostCrypto::to_der(&record.key)?,
            }],
            needed: 1,
        }))
    }

    fn render(action: roles::Action) -> Result<roles::Rendered, HostTypes::Error> {
        if action.service != "auth-sig" {
            return Err(Unauthorized("render: not an action of auth-sig".to_string()).into());
        }
        Ok(roles::Rendered {
            headline: own_headline(&action.method),
            detail: Some("/#/security".to_string()),
        })
    }

    /// An account under auth-sig sends at once or not at all: it is never
    /// "working on" a send.
    fn working_on(
        _account: String,
        _action: roles::Action,
    ) -> Result<roles::Working, HostTypes::Error> {
        Ok(roles::Working {
            state: roles::WorkingState::None,
            headline: String::new(),
            link: None,
        })
    }

    fn page(account: String) -> Result<String, HostTypes::Error> {
        account_number(&account)?;
        Ok("/#/security".to_string())
    }

    /// The account itself may do everything; nobody else acts as it.
    fn level(account: String, person: String) -> Result<roles::Level, HostTypes::Error> {
        account_number(&account)?;
        Ok(if account == person {
            roles::Level::Approve
        } else {
            roles::Level::None
        })
    }
}

bindings::export!(AuthSig with_types_in bindings);
