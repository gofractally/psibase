//! WHO MAY ASK THE THREE QUESTIONS whose answers are taken as an account's:
//! `wrap`, the claim and the proof. Decided here from the caller's name
//! alone (the host's `get-sender`), with no host in it, so that a test can
//! hold it.

/// The host: Home's dock, which unwinds a send through the auth plugins.
pub const HOST: &str = "home";
/// The plugin that puts together the transaction the person approved.
pub const TRANSACT: &str = "transact";
/// The auth service of accounts owned by another account
/// (packages/system/AuthDelegate).
pub const OWNED_ACCOUNTS: &str = "auth-delg";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// `roles-hook-auth.wrap`
    Wrap,
    /// `transact-hook-user-auth.on-user-auth-claim`
    Claim,
    /// `transact-hook-user-auth.on-user-auth-proof`
    Proof,
}

/// Whether the plugin of `sender` may ask.
///
/// `wrap`: the host alone. The claim: the transact plugin alone. The
/// proof: the transact plugin, and THE PLUGIN OF `auth-delg`, for the
/// proof alone.
///
/// WHY auth-delg's plugin is let in for the proof: an account under
/// `auth-delg` is owned by another account, and the chain accepts a
/// transaction sent as it when its owner's auth service accepts the
/// signatures (`auth-delg::checkAuthSys` asks this service about the
/// owner). The transact plugin asks the SENDER's auth plugin for the proof;
/// for an owned account that is auth-delg's plugin, which has no key and
/// passes the ask on here under the owner's name. The proof is a signature
/// by the account's key, so the admission rests on that plugin holding ITS
/// caller to transact and passing on the hash it was given, unchanged
/// (packages/system/AuthDelegate/plugin/src/logic.rs: `only_transact`,
/// `proof_ask`). It answers the claim and `wrap` from the owner's public
/// key record itself, so it is not let in for those.
///
/// REMOVE WITH THE OLD-STYLE PLUGINS: this admission is there only because
/// the old-style (WIT) plugins ask the sender's auth plugin by name; it
/// goes when they are replaced.
pub fn may_ask(ask: Ask, sender: &str) -> bool {
    match ask {
        Ask::Wrap => sender == HOST,
        Ask::Claim => sender == TRANSACT,
        Ask::Proof => sender == TRANSACT || sender == OWNED_ACCOUNTS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // FAULT: auth-delg's plugin is let in for more than the proof (`wrap`,
    // the claim); or a plugin other than transact and auth-delg is given a
    // proof (a signature by the person's key over a hash of its choosing);
    // or transact, the host or auth-delg is refused what it is there for.
    #[test]
    fn auth_delg_is_let_in_for_the_proof_and_for_nothing_else() {
        assert!(may_ask(Ask::Proof, "transact"));
        assert!(may_ask(Ask::Proof, "auth-delg"));
        assert!(may_ask(Ask::Claim, "transact"));
        assert!(may_ask(Ask::Wrap, "home"));
        // auth-delg: not `wrap`, not the claim.
        assert!(!may_ask(Ask::Wrap, "auth-delg"));
        assert!(!may_ask(Ask::Claim, "auth-delg"));
        // Nobody else, for anything: another auth service's plugin, an
        // app's, this service's own, the host for a proof, no name at all,
        // a name that only looks like one let in.
        for other in [
            "auth-multi",
            "auth-any",
            "auth-sig",
            "home",
            "supervisor",
            "accounts",
            "evil-app",
            "",
            "auth-delg ",
            "Auth-Delg",
            "auth-delg2",
            "transact2",
        ] {
            assert!(!may_ask(Ask::Proof, other), "proof: {other:?}");
            if other != "home" {
                assert!(!may_ask(Ask::Wrap, other), "wrap: {other:?}");
            }
            assert!(!may_ask(Ask::Claim, other), "claim: {other:?}");
        }
        assert!(!may_ask(Ask::Wrap, "transact"));
        // The names are the accounts the services run on.
        assert_eq!(TRANSACT, psibase::services::transact::SERVICE.to_string());
        assert_eq!(
            OWNED_ACCOUNTS,
            psibase::services::auth_delegate::SERVICE.to_string()
        );
    }
}
