use psibase::plugin_error;

plugin_error! {
    pub ErrorType
    VaultLocked() => "The vault is locked",
    NoVault() => "This account has no vault in this browser",
    SignedOut() => "Nobody is signed in to this app",
    VaultUnavailable(msg: String) => "The vault could not be reached: {msg}",
    VaultRefused(msg: String) => "The vault refused: {msg}",
}
