//! ADOPTING AN ACCOUNT FOR AN APP, AND LOGGING A KNOWN ONE IN TO IT: what is
//! checked, stored and recorded, and in which order.
//!
//! - NOT FOR ONE OF THE NODE'S OWN SERVICES (node_own.rs,
//!   gofractally/psibase#3386): refused first, in words. The network is
//!   asked nothing, no key is imported, the account is not made known to
//!   this device, no log-in is tried and nothing is recorded. (The log-in
//!   refuses such a name itself, kept_token.rs; an adoption with a key that
//!   was refused only there would leave the key imported and the account
//!   known.)
//! - AN ADOPTION WITH A KEY stores nothing unless every check passes. The
//!   log-in needs the key, so the key is imported and the account made known
//!   before it; the app is recorded only after the log-in.
//! - AN ADOPTION OF AN ACCOUNT WHOSE KEY THE KEY VAULT HOLDS, and THE LOG-IN
//!   OF A KNOWN ACCOUNT, store nothing unless the log-in succeeds.
//!
//! This file names nothing else of the plugin but that rule: what it asks of
//! the plugins is the trait `Host`. So it is under a test on the build
//! machine's own target (tests/adopt.rs), where a played host answers; the
//! plugins' side is import.rs.

use crate::node_own::refused;

/// What an adoption and the log-in of a known account ask of the plugins.
pub trait Host {
    /// A failure, as the plugin that failed said it.
    type Failed;

    /// `account` is an account of the network whose keys are auth-sig's.
    /// Stores nothing.
    fn check_account(&mut self, account: &str) -> Result<(), Self::Failed>;
    /// `key` is a key the network takes for `account`. Stores nothing.
    fn check_key(&mut self, account: &str, key: &str) -> Result<(), Self::Failed>;
    /// `key` is put into the host's key store.
    fn import_key(&mut self, key: &str) -> Result<(), Self::Failed>;
    /// `account` is one this device knows.
    fn known(&mut self, account: &str) -> Result<(), Self::Failed>;
    /// `account` becomes one this device knows.
    fn make_known(&mut self, account: &str);
    /// `account` is logged in to `app` (kept_token.rs).
    fn login(&mut self, account: &str, app: &str) -> Result<(), Self::Failed>;
    /// `app` is among the apps `account` was entered into.
    fn add_connected_app(&mut self, account: &str, app: &str);
    /// The error for: the app named is one of the node's own services.
    /// `words`: node_own.rs `refused`.
    fn not_an_app(&mut self, words: String) -> Self::Failed;
}

/// `account`, with the key the visitor gave for it, is adopted and logged in
/// to `app`.
pub fn adopt_account<H: Host>(
    host: &mut H,
    account: &str,
    key: &str,
    app: &str,
) -> Result<(), H::Failed> {
    if let Some(words) = refused(app) {
        return Err(host.not_an_app(words));
    }

    // Nothing is stored unless every check passes.
    host.check_account(account)?;
    host.check_key(account, key)?;

    // As import-existing does.
    host.import_key(key)?;
    host.make_known(account);

    // The log-in needs the key imported above. It changes nothing if it
    // fails.
    host.login(account, app)?;
    host.add_connected_app(account, app);
    Ok(())
}

/// `account`, whose active key the key vault holds already, is adopted and
/// logged in to `app`. Nothing is stored unless the log-in, which that key
/// signs, succeeds.
pub fn adopt_vault_account<H: Host>(
    host: &mut H,
    account: &str,
    app: &str,
) -> Result<(), H::Failed> {
    if let Some(words) = refused(app) {
        return Err(host.not_an_app(words));
    }

    host.check_account(account)?;
    host.login(account, app)?;
    host.make_known(account);
    host.add_connected_app(account, app);
    Ok(())
}

/// `account`, which this device knows, is logged in to `app` and the two are
/// connected. Nothing changes if the log-in fails.
pub fn login_for<H: Host>(host: &mut H, app: &str, account: &str) -> Result<(), H::Failed> {
    if let Some(words) = refused(app) {
        return Err(host.not_an_app(words));
    }

    host.known(account)?;
    host.login(account, app)?;
    host.add_connected_app(account, app);
    Ok(())
}
