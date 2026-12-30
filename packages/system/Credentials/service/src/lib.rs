mod tables;

pub const CRED_SYS: psibase::AccountNumber = psibase::account!("cred-sys");

#[psibase::service(name = "credential", tables = "tables::tables")]
pub mod service {
    use crate::tables::tables::*;
    use crate::CRED_SYS;
    use psibase::services::{
        transact::{ServiceMethod, Wrapper as Transact},
        virtual_server::Wrapper as VirtualServer,
    };
    use psibase::*;

    #[action]
    fn init() {
        InitRow::init();
    }

    #[pre_action(exclude(init))]
    fn check_init() {
        let table = InitTable::read();
        assert!(
            table.get_index_pk().get(&()).is_some(),
            "service not inited",
        );
    }

    #[action]
    #[allow(non_snake_case)]
    fn canAuthUserSys(user: AccountNumber) {
        assert_eq!(
            user, CRED_SYS,
            "only {CRED_SYS} can use credentials as an auth service",
        );
    }

    /// WHO BILLS ON THIS NETWORK, by `transact`'s word
    /// (`getBillingService`): this service names no billing account of
    /// its own. Nothing where `transact` names the null account: nobody
    /// bills there, a credential has no reserve of fuel, and nothing is
    /// asked of anybody. (The call aborts the action if it fails: a read
    /// that fails is never taken for "nobody bills".)
    ///
    /// What is asked of the account that bills is two actions, as
    /// `cred-sys` (`as_cred_sys`): `bill_to_sub(reserve)` and
    /// `del_res_sub(reserve)`, with `is_billing_enabled()` before the
    /// first. They are of the resource service's interface
    /// (`psibase::services::virtual_server`), whatever account answers
    /// it; the one list of what the invite road asks of a billing
    /// service is the invite service's own (its Invite.cpp, where the
    /// invite service lives: this tree has none).
    fn billing() -> Option<AccountNumber> {
        let named = Transact::call().getBillingService();
        (named.value != 0).then_some(named)
    }

    /// A call of `billing` sent by `cred-sys` (`transact.runAs`: this
    /// service is that account's auth service).
    fn as_cred_sys(billing: AccountNumber) -> RunAsCaller {
        RunAsCaller {
            sender: CRED_SYS,
            service: billing,
            allowed_actions: Vec::new(),
        }
    }

    fn now() -> TimePointSec {
        let native = KvHandle::new(psibase::DbId::Native, &[], KvMode::Read);
        let status = kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key())
            .unwrap()
            .unwrap();

        psibase::seconds_of(status.current.time)
    }

    #[action]
    #[allow(non_snake_case)]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        use psibase::services::transact::auth_interface::*;

        assert_eq!(sender, CRED_SYS, "sender must be {}", CRED_SYS);

        assert_eq!(claims.len(), 1, "Must be exactly one claim");
        let claim = &claims[0];

        let credential = CredentialTable::read()
            .get_index_by_pkh()
            .get(&psibase::sha256(&claim.rawData))
            .expect("Claim uses an invalid credential");

        // FIRST_AUTH_FLAG is set when this check is running for the top-level action and
        // we are NOT executing speculatively. The transaction is then
        // billed to the credential's reserve BY THE ACCOUNT THAT BILLS,
        // where one does and has switched billing on. (`transact` is
        // asked who bills only here, inside its own `execTrx`.)
        if (flags & FIRST_AUTH_FLAG) != 0 && get_sender() == psibase::services::transact::SERVICE {
            if let Some(billing) =
                billing().filter(|named| VirtualServer::call_to(*named).is_billing_enabled())
            {
                VirtualServer::with_caller(as_cred_sys(billing))
                    .bill_to_sub(credential.id.to_string());
            }
        }

        // The claim was checked by the code its hash names. It counts only
        // where that code is what a verifier allowed for this type of key
        // holds now (doc/consensus/claims-build.md, 3.3).
        assert!(
            psibase::is_current_checker(&claim.verifier, &claim.rawData),
            "Claim must name a verifier allowed for its key",
        );

        assert_eq!(
            action.service, credential.issuer,
            "Can only call actions on the credential issuer service",
        );
        assert!(
            credential.allowed_actions.contains(&action.method),
            "Action {} not allowed using this credential",
            action.method
        );

        assert!(
            credential.expiry_date.is_none() || credential.expiry_date.unwrap() > now(),
            "Credential expired",
        );
        true
    }

    #[action]
    #[allow(non_snake_case)]
    #[allow(unused_variables)]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        Vec::new()
    }

    #[action]
    #[allow(non_snake_case)]
    #[allow(unused_variables)]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        abort_message("isAuthSys not supported");
    }

    #[action]
    #[allow(non_snake_case)]
    #[allow(unused_variables)]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        abort_message("isRejectSys not supported");
    }

    /// Issues a credential
    ///
    /// Parameters:
    /// - `pubkey_fingerprint`: The fingerprint of the credential public key
    /// - `expires`: The number of seconds until the credential expires
    /// - `allowed_actions`: The actions that the credential is allowed to call on the issuer service
    ///
    /// This action is meant to be called inline by another service.
    /// The caller service is the credential issuer.
    ///
    /// A transaction sent from the CREDENTIAL_SENDER account must include a proof for a claim
    /// that matches the specified public key.
    #[action]
    fn issue(
        pubkey_fingerprint: Checksum256,
        expires: Option<u32>,
        allowed_actions: Vec<MethodNumber>,
    ) -> u32 {
        Credential::add(pubkey_fingerprint, expires, allowed_actions)
    }

    // A credential's fuel is the reserve of `cred-sys` named by the
    // credential's id, WITH THE ACCOUNT THAT BILLS: the escrow that account
    // holds for `cred-sys` under the reserve's kind and the tag of the id
    // in decimal (for the resource service at its own account,
    // `fuel_address(CRED_SYS, Some(id))` of
    // `psibase::services::virtual_server`). Whoever funds a credential
    // transfers into it, in the token resources are billed in; this service
    // takes no part. A transaction signed by the credential is billed to it
    // (`checkAuthSys`), and `consume` returns what is left to `cred-sys`.
    // Where nobody bills a credential has no fuel, and is used all the same.

    /// Gets the fingerprint of the specified credential pubkey
    #[allow(non_snake_case)]
    #[action]
    fn getFingerprint(id: u32) -> Checksum256 {
        CredentialTable::read()
            .get_index_pk()
            .get(&id)
            .expect("Credential DNE")
            .pubkey_fingerprint
    }

    /// Gets the `expiry_date` of the specified credential
    #[action]
    fn get_expiry_date(id: u32) -> Option<TimePointSec> {
        CredentialTable::read()
            .get_index_pk()
            .get(&id)
            .expect("Credential DNE")
            .expiry_date
    }

    /// Gets the `id` of the active credential: the one whose key a claim of
    /// the transaction carries. A claim counts only where the code its hash
    /// names is what a verifier allowed for the key holds now, as in
    /// `checkAuthSys`: any stored code can check a claim, so the key a
    /// claim carries says nothing by itself
    /// (doc/consensus/claims-build.md, 3.3).
    #[action]
    fn get_active() -> Option<u32> {
        let claims = Transact::call().getTransaction().claims;
        let table = CredentialTable::read().get_index_by_pkh();

        let mut active_id = None;
        let now = psibase::seconds_of(Transact::call().currentBlock().time);
        for claim in claims {
            if !psibase::is_current_checker(&claim.verifier, &claim.rawData) {
                continue;
            }
            if let Some(credential) = table.get(&psibase::sha256(&claim.rawData)) {
                assert!(
                    active_id.is_none(),
                    "Only one active credential is supported",
                );
                assert!(
                    credential.expiry_date.is_none() || credential.expiry_date.unwrap() > now,
                    "Credential expired",
                );
                active_id = Some(credential.id);
            }
        }

        active_id
    }

    /// Deletes the specified credential.
    /// Can only be called by the credential's issuer.
    #[action]
    fn consume(id: u32) {
        let table = CredentialTable::read_write();

        let credential = table.get_index_pk().get(&id).expect("Credential DNE");
        assert_eq!(credential.issuer, get_sender(), "Unauthorized");
        table.remove(&credential);

        // Avoid orphaned resources: what is left of the credential's
        // reserve returns to `cred-sys`, with the account that bills now.
        // Where nobody bills there is no reserve, and nobody is called.
        if let Some(billing) = billing() {
            VirtualServer::with_caller(as_cred_sys(billing)).del_res_sub(id.to_string());
        }
    }
}

#[cfg(test)]
mod tests;
