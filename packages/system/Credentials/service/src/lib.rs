mod tables;

pub const CRED_SYS: psibase::AccountNumber = psibase::account!("cred-sys");

#[psibase::service(name = "credential", tables = "tables::tables")]
pub mod service {
    use crate::tables::tables::*;
    use crate::CRED_SYS;
    use psibase::services::transact::{ServiceMethod, Wrapper as Transact};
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

    fn now() -> TimePointSec {
        let native = KvHandle::new(psibase::DbId::Native, &[], KvMode::Read);
        let status = kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key())
            .unwrap()
            .unwrap();

        psibase::seconds_of(status.current.time)
    }

    #[action]
    #[allow(non_snake_case)]
    #[allow(unused_variables)]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        assert_eq!(sender, CRED_SYS, "sender must be {}", CRED_SYS);

        assert_eq!(claims.len(), 1, "Must be exactly one claim");
        let claim = &claims[0];

        let credential = CredentialTable::read()
            .get_index_by_pkh()
            .get(&psibase::sha256(&claim.rawData))
            .expect("Claim uses an invalid credential");

        assert!(
            credential.is_checked_by_its_verifier(claim),
            "Claim must name the code of the credential's verifier",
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
    /// - `verifier`: The account of the verify service that checks proofs made with the key.
    ///   It must be a verify service of this chain.
    /// - `expires`: The number of seconds until the credential expires
    /// - `allowed_actions`: The actions that the credential is allowed to call on the issuer service
    ///
    /// This action is meant to be called inline by another service.
    /// The caller service is the credential issuer.
    ///
    /// A transaction sent from the CREDENTIAL_SENDER account must include a proof for a claim
    /// that matches the specified public key and names the code `verifier` holds when the
    /// transaction runs.
    #[action]
    fn issue(
        pubkey_fingerprint: Checksum256,
        verifier: AccountNumber,
        expires: Option<u32>,
        allowed_actions: Vec<MethodNumber>,
    ) -> u32 {
        assert!(
            psibase::checker_hash(verifier).is_some(),
            "{verifier} is not a verify service of this chain",
        );
        Credential::add(pubkey_fingerprint, verifier, expires, allowed_actions)
    }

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
    /// the transaction carries. A claim counts only where it names the code
    /// the credential's verifier holds now, as in `checkAuthSys`.
    #[action]
    fn get_active() -> Option<u32> {
        let claims = Transact::call().getTransaction().claims;
        let table = CredentialTable::read().get_index_by_pkh();

        let mut active_id = None;
        let now = psibase::seconds_of(Transact::call().currentBlock().time);
        for claim in claims {
            if let Some(credential) = table
                .get(&psibase::sha256(&claim.rawData))
                .filter(|credential| credential.is_checked_by_its_verifier(&claim))
            {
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
    }
}

#[cfg(test)]
mod tests;
