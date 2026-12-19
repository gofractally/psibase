use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>
    InvalidActionName(msg: &'a str) => "Invalid action name: {msg}",
    NotLoggedIn(msg: &'a str) => "Requires a logged-in user: {msg}",
    WrongOrigin(origin: &'a str) => "Cannot be called by {origin}",
    ClaimProofMismatch => "Number of proofs does not match number of claims",
    BadResponse(msg: &'a str) => "Bad response: {msg}",
    ConnectionChanged(msg: &'a str) => "Transaction account guard: {msg}",
    PrePublishHook(msg: &'a str) => "Pre-publication hook: {msg}",
    InvalidActionAccount(name: &'a str) => "Invalid action account: {name}",
}
