use psibase::plugin_error;

plugin_error! {
    pub ErrorType
    CannotCreateAccount() => "Cannot create account",
    NobodyToAccept() => "Nobody is logged in to accept the invite",
}
