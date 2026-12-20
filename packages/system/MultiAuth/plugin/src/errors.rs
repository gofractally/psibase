use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>

    Unauthorized(msg: &'a str) => "Unauthorized: {msg}",
    InvalidAccountName(msg: &'a str) => "Invalid account name: {msg}",
    InvalidLevel(msg: &'a str) => "Not a level: {msg}",
    BadAnswer(msg: String) => "The shared-account service's answer: {msg}",
    Refused(msg: String) => "{msg}",
    NotThisService(msg: &'a str) => "Not an action of the shared-account service: {msg}",
    // THE MARK of "the account's own send was refused because the account has no fuel": its message
    // begins with the kind `out-of-fuel: ` (logic.rs `out_of_fuel`), and the pages go by the kind.
    // (Last, so that no other error's code moves.)
    OutOfFuel(account: String) { crate::logic::out_of_fuel(account) },
}
