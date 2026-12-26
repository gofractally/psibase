use crate::bindings::host::client::api as Client;
use crate::bindings::host::http::api as Server;
use crate::bindings::host::types::types as CommonTypes;
use crate::bindings::host::types::types::Pem;
use crate::errors::ErrorType::*;
use crate::types::{
    AccWithKeyResponse, AuthKey, OptionalResponse, Response, Status, StatusListResponse,
    StatusResponse,
};

/// The account's active key and the verifier stored with it: what a claim
/// for the account is made of. The verifier is the account's choice, so it is
/// read from the chain and not derived from the key.
pub fn get_key_record(account_name: &str) -> Result<AuthKey, CommonTypes::Error> {
    let user_key_json = Server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ active {{ key verifier }} }} }}",
        account_name
    ))?;

    let summary_val = serde_json::from_str::<Response>(&user_key_json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;

    Ok(summary_val.data.account.active)
}

pub fn get_pubkey(account_name: &str) -> Result<Pem, CommonTypes::Error> {
    Ok(get_key_record(account_name)?.key)
}

pub fn find_pubkey(account_name: &str) -> Result<Option<Pem>, CommonTypes::Error> {
    let name = psibase::AccountNumber::from_exact(account_name)
        .map_err(|_| InvalidAccountName(account_name))?;
    let json = Server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ active {{ key verifier }} }} }}",
        name
    ))?;

    let response = serde_json::from_str::<OptionalResponse>(&json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;

    Ok(response.data.account.map(|record| record.active.key))
}

pub fn get_accounts_with_key(public_key: &str) -> Result<Vec<String>, CommonTypes::Error> {
    let mut accounts = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let json = Server::post_graphql_get_json(&format!(
            "query {{ accWithKey(pubkeyPem: {}, first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ account }} }} }} }}",
            serde_json::to_string(public_key).unwrap(),
            serde_json::to_string(&after).unwrap(),
        ))?;

        let response = serde_json::from_str::<AccWithKeyResponse>(&json)
            .map_err(|e| JsonDecodeError(e.to_string()))?;
        let connection = response.data.accWithKey;
        accounts.extend(connection.edges.into_iter().map(|edge| edge.node.account));

        match connection.pageInfo.endCursor {
            Some(cursor) if connection.pageInfo.hasNextPage => after = Some(cursor),
            _ => break,
        }
    }
    Ok(accounts)
}

/// What the page of an account reads of its record.
const STATUS_FIELDS: &str = "account owner { key verifier seq } active { key verifier seq } partner pauseSeconds freezeSeconds state stateSince stateUntil pending { kind owner { key verifier seq } partner pauseSeconds freezeSeconds requested } recoveryRequests { id owner { key verifier seq } active { key verifier seq } time }";

pub fn get_status(account_name: &str) -> Result<Option<Status>, CommonTypes::Error> {
    let name = psibase::AccountNumber::from_exact(account_name)
        .map_err(|_| InvalidAccountName(account_name))?;
    let json = Server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ {} }} }}",
        name, STATUS_FIELDS
    ))?;
    let response = serde_json::from_str::<StatusResponse>(&json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;
    Ok(response.data.account)
}

/// Every account of one of the two lists a recovery partner may read
/// (`accountsByPartner`, `requestsForPartner`). The service answers them to
/// the partner's own session and refuses anybody else.
pub fn get_partner_list(query: &str, partner: &str) -> Result<Vec<Status>, CommonTypes::Error> {
    let name =
        psibase::AccountNumber::from_exact(partner).map_err(|_| InvalidAccountName(partner))?;
    let mut accounts = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let json = Server::post_graphql_get_json(&format!(
            "query {{ {}(partner: \"{}\", first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ {} }} }} }} }}",
            query,
            name,
            serde_json::to_string(&after).unwrap(),
            STATUS_FIELDS,
        ))?;
        let mut response = serde_json::from_str::<StatusListResponse>(&json)
            .map_err(|e| JsonDecodeError(e.to_string()))?;
        let connection = response
            .data
            .remove(query)
            .ok_or_else(|| JsonDecodeError(format!("no {query} in the reply")))?;
        accounts.extend(connection.edges.into_iter().map(|edge| edge.node));
        match connection.pageInfo.endCursor {
            Some(cursor) if connection.pageInfo.hasNextPage => after = Some(cursor),
            _ => break,
        }
    }
    Ok(accounts)
}

pub fn from_transact() -> bool {
    Client::get_sender() == psibase::services::transact::SERVICE.to_string()
}

// ---------------------------------------------------------------------------
// WHO IS GIVEN A PROOF (a signature by an account's key over a hash).

/// The auth service of shared accounts (packages/system/MultiAuth). Its
/// plugin is let in for a PROOF and for nothing else: `proof_of`.
pub const SHARED_ACCOUNTS: &str = "auth-multi";

/// Who asks for a proof, told from THE HOST'S OWN STAMP OF THE CALLER
/// (`host:client` `get-sender`) compared with one fixed name each: no
/// pattern, no list read from anywhere, nothing a caller says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofCaller {
    /// The plugin that puts a transaction together.
    Transact,
    /// The plugin of the shared-account service.
    SharedAccounts,
}

pub fn proof_caller(sender: &str) -> Option<ProofCaller> {
    if sender == psibase::services::transact::SERVICE.to_string() {
        Some(ProofCaller::Transact)
    } else if sender == SHARED_ACCOUNTS {
        Some(ProofCaller::SharedAccounts)
    } else {
        None
    }
}

/// WHO THIS PLUGIN'S OWN `sign` (`keyvault`: any hash, any key the device's
/// key store keeps) LETS THROUGH WITHOUT THE PERSON'S STANDING LEAVE: the
/// transact plugin and nobody else. THE SHARED-ACCOUNT PLUGIN IS NOT AMONG
/// THEM: it is given a proof through `proof_of` and no other signature.
/// Anybody not named here is held to the trust the person gave that caller
/// (`define_trust!`: `sign` is of the level High).
pub fn sign_unasked() -> Vec<String> {
    vec![psibase::services::transact::SERVICE.to_string()]
}

/// What the proof's hook asks outside itself, so that a test can play it.
pub trait ProofHost: crate::signer::Keys {
    /// The host's stamp of the plugin that calls.
    fn sender(&mut self) -> String;

    /// The account signed in here, as the host says it to this plugin.
    fn signed_in(&mut self) -> Option<String>;

    /// A signature of `hash` with the key store's key for `public_key`, as
    /// the transaction's own plugin has always been given one (this
    /// plugin's `sign`, which lets that plugin through).
    fn sign_for_transact(
        &mut self,
        hash: Vec<u8>,
        public_key: Vec<u8>,
    ) -> Result<Vec<u8>, Self::Error>;

    /// The same signature for the shared-account plugin, made by the host's
    /// key store directly: `sign` asks the person about any caller that is
    /// not the transaction's plugin, and this caller was let in by
    /// `proof_of`.
    fn sign_for_member(
        &mut self,
        hash: Vec<u8>,
        public_key: Vec<u8>,
    ) -> Result<Vec<u8>, Self::Error>;
}

/// Why no proof is given.
#[derive(Debug, PartialEq, Eq)]
pub enum NoProof<E> {
    /// The caller may not ask, or not for this account: nothing was read
    /// and nothing was signed.
    Refused,
    /// A read or the key store failed.
    Failed(E),
}

/// THE PROOF for `account` over `hash`, which is signed AS IT WAS HANDED
/// OVER.
///
/// THE TRANSACTION'S OWN PLUGIN: as it always was. The key is the claim's,
/// which it hands back (`signer::proof_key`).
///
/// THE PLUGIN OF `auth-multi`, for the proof alone (gofractally/psibase#3031).
/// WHY: an account under `auth-multi` whose record takes ONE member's
/// approval is sent as itself with that member's signature (the chain asks
/// `auth-multi`, which asks the member's own auth service about the claim).
/// The transact plugin asks the SENDER's auth plugin for the proof; for a
/// shared account that is auth-multi's plugin, which has no key and passes
/// the ask on here under the member's name. It is given less than transact:
///   - only for THE ACCOUNT SIGNED IN HERE: the proof is only ever the
///     signed-in person's own;
///   - only with THAT ACCOUNT'S OWN KEY, read from its record: a key the
///     caller hands in is never used.
/// What it can do with that is have the person's key prove a hash it
/// chooses, so the admission rests on that plugin answering nobody but
/// transact and passing on the hash it was given, unchanged
/// (packages/system/MultiAuth/plugin/src/logic.rs: `who_signs`, `proof_ask`,
/// and their tests). It is not let in for a claim or for `wrap`: it reads
/// the member's claim from the open key record.
///
/// REMOVE WITH THE OLD-STYLE PLUGINS: the admission is there only because
/// the old-style (WIT) plugins ask the sender's auth plugin by name.
pub fn proof_of<H: ProofHost>(
    host: &mut H,
    account: &str,
    hash: Vec<u8>,
    claim_key: Option<Vec<u8>>,
) -> Result<Vec<u8>, NoProof<H::Error>> {
    match proof_caller(&host.sender()) {
        None => Err(NoProof::Refused),
        Some(ProofCaller::Transact) => {
            let key =
                crate::signer::proof_key(host, account, claim_key).map_err(NoProof::Failed)?;
            host.sign_for_transact(hash, key).map_err(NoProof::Failed)
        }
        Some(ProofCaller::SharedAccounts) => {
            // Only the account signed in here: asked before anything is read.
            if host.signed_in().as_deref() != Some(account) {
                return Err(NoProof::Refused);
            }
            // That account's OWN key, from its record: whatever key was
            // handed in is not looked at.
            let key = crate::signer::proof_key(host, account, None).map_err(NoProof::Failed)?;
            host.sign_for_member(hash, key).map_err(NoProof::Failed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signer::Keys;

    /// A played host: who calls and who is signed in; an account's key
    /// record; and what was read, and what was signed for whom.
    struct Played {
        sender: &'static str,
        signed_in: Option<&'static str>,
        reads: Vec<String>,
        /// (for whom it was signed, the hash, the key)
        signed: Vec<(&'static str, Vec<u8>, Vec<u8>)>,
        asked_who_is_signed_in: usize,
    }

    fn played(sender: &'static str, signed_in: Option<&'static str>) -> Played {
        Played {
            sender,
            signed_in,
            reads: Vec::new(),
            signed: Vec::new(),
            asked_who_is_signed_in: 0,
        }
    }

    impl Keys for Played {
        type Error = String;

        fn key_record(&mut self, account: &str) -> Result<(String, String), String> {
            self.reads.push(account.to_string());
            Ok((format!("PEM of {account}"), "verify-sig".to_string()))
        }

        fn claim_der(&mut self, key: String) -> Result<Vec<u8>, String> {
            Ok(format!("DER of {key}").into_bytes())
        }

        fn proof_der(&mut self, key: String) -> Result<Vec<u8>, String> {
            Ok(format!("DER of {key}").into_bytes())
        }
    }

    impl ProofHost for Played {
        fn sender(&mut self) -> String {
            self.sender.to_string()
        }

        fn signed_in(&mut self) -> Option<String> {
            self.asked_who_is_signed_in += 1;
            self.signed_in.map(str::to_string)
        }

        fn sign_for_transact(&mut self, hash: Vec<u8>, key: Vec<u8>) -> Result<Vec<u8>, String> {
            self.signed.push(("transact", hash, key));
            Ok(b"signed for transact".to_vec())
        }

        fn sign_for_member(&mut self, hash: Vec<u8>, key: Vec<u8>) -> Result<Vec<u8>, String> {
            self.signed.push(("member", hash, key));
            Ok(b"signed for the member".to_vec())
        }
    }

    fn hash() -> Vec<u8> {
        (1..=32).collect()
    }

    fn own_key(account: &str) -> Vec<u8> {
        format!("DER of PEM of {account}").into_bytes()
    }

    // FAULT: a plugin that is not auth-multi's is given a proof because of
    // a name it SAYS (the account it asks for, a key it hands in), or
    // because its own name only looks like one let in. The caller is the
    // host's stamp, compared whole with one fixed name; for anybody else
    // nothing is read and nothing is signed.
    #[test]
    fn another_plugin_that_names_itself_auth_multi_is_refused() {
        for sender in [
            "evil-app",
            "auth-multi2",
            "auth-mult",
            "Auth-Multi",
            "auth-multi ",
            " auth-multi",
            "xauth-multi",
            "auth-multi.evil",
            "auth-delg",
            "auth-sig",
            "home",
            "supervisor",
            "accounts",
            "transact2",
            "",
        ] {
            // It asks for an account named like the service and for an
            // ordinary one, each the one signed in here (so that nothing
            // but the caller's stamp stands in the way), and hands in a
            // key called like the service.
            for account in ["auth-multi", "alice"] {
                let mut host = played(sender, Some(account));
                let handed = Some(b"auth-multi".to_vec());
                assert_eq!(
                    proof_of(&mut host, account, hash(), handed),
                    Err(NoProof::Refused),
                    "{sender:?} for {account}"
                );
                assert_eq!(host.reads, Vec::<String>::new(), "{sender:?}");
                assert_eq!(host.signed, vec![], "{sender:?}");
            }
        }
        // The two that are let in, by exactly their names.
        assert_eq!(proof_caller("transact"), Some(ProofCaller::Transact));
        assert_eq!(
            proof_caller("auth-multi"),
            Some(ProofCaller::SharedAccounts)
        );
        let mut host = played("auth-multi", Some("alice"));
        assert_eq!(
            proof_of(&mut host, "alice", hash(), None),
            Ok(b"signed for the member".to_vec())
        );
    }

    // FAULT: what is signed is not the hash that was handed over (hashed
    // again, cut, reversed, another's): for the transact plugin, and for
    // the shared-account plugin, which passes on what transact handed it.
    #[test]
    fn the_hash_that_is_proved_is_the_hash_handed_over() {
        let mut host = played("transact", Some("alice"));
        proof_of(
            &mut host,
            "alice",
            hash(),
            Some(b"the claim's key".to_vec()),
        )
        .unwrap();
        assert_eq!(
            host.signed,
            vec![("transact", hash(), b"the claim's key".to_vec())]
        );

        let mut host = played("auth-multi", Some("alice"));
        proof_of(&mut host, "alice", hash(), None).unwrap();
        assert_eq!(host.signed, vec![("member", hash(), own_key("alice"))]);
    }

    // FAULT: the shared-account plugin is given a signature by a key it
    // hands in (any key the device's key store keeps), not by the named
    // account's own.
    #[test]
    fn for_the_shared_account_plugin_the_key_is_the_named_accounts_own_never_one_handed_in() {
        let mut host = played("auth-multi", Some("alice"));
        let handed = Some(b"another key the device keeps".to_vec());
        proof_of(&mut host, "alice", hash(), handed).unwrap();
        assert_eq!(host.signed, vec![("member", hash(), own_key("alice"))]);
        // (Read from the account's record, once.)
        assert_eq!(host.reads, ["alice"]);
    }

    // FAULT: the shared-account plugin is given a proof of an account that
    // is not the one signed in here (another account whose key the device
    // keeps): the proof is only ever the signed-in person's own.
    #[test]
    fn the_shared_account_plugin_is_given_a_proof_of_the_account_signed_in_here_and_of_no_other() {
        for (signed_in, account) in [
            (Some("alice"), "bob"),
            (Some("alice"), "auth-multi"),
            (Some("alice"), "alice2"),
            (Some("alice"), ""),
            (None, "alice"),
            (None, ""),
        ] {
            let mut host = played("auth-multi", signed_in);
            assert_eq!(
                proof_of(&mut host, account, hash(), Some(own_key("bob"))),
                Err(NoProof::Refused),
                "{signed_in:?} asks for {account:?}"
            );
            assert_eq!(host.reads, Vec::<String>::new());
            assert_eq!(host.signed, vec![]);
        }
    }

    // FAULT: the shared-account plugin (or anybody but the transact plugin)
    // is let through this plugin's own `sign` without the person's leave:
    // it could then have ANY key of the device's store sign ANY hash, past
    // everything `proof_of` holds it to.
    #[test]
    fn the_plugins_own_sign_lets_nobody_but_the_transact_plugin_through_unasked() {
        assert_eq!(sign_unasked(), ["transact"]);
    }

    // FAULT: the transact plugin's own ask is changed by any of this: it
    // is asked who is signed in, refused for an account that is not, made
    // to read the key record though it handed the claim back, or signed
    // for by the other road.
    #[test]
    fn the_transact_plugins_own_ask_is_as_it_was() {
        // Whoever is signed in, and for whichever account: the claim's key.
        for signed_in in [Some("alice"), Some("bob"), None] {
            let mut host = played("transact", signed_in);
            assert_eq!(
                proof_of(
                    &mut host,
                    "alice",
                    hash(),
                    Some(b"the claim's key".to_vec())
                ),
                Ok(b"signed for transact".to_vec())
            );
            assert_eq!(host.reads, Vec::<String>::new());
            assert_eq!(host.asked_who_is_signed_in, 0);
            assert_eq!(
                host.signed,
                vec![("transact", hash(), b"the claim's key".to_vec())]
            );
        }
        // With no claim handed back the key is read, once, as before.
        let mut host = played("transact", None);
        proof_of(&mut host, "alice", hash(), None).unwrap();
        assert_eq!(host.reads, ["alice"]);
        assert_eq!(host.signed, vec![("transact", hash(), own_key("alice"))]);
    }
}
