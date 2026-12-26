use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>
    InvalidActionName(msg: &'a str) => "Invalid action name: {msg}",
    NotLoggedIn(msg: &'a str) => "Requires a logged-in user: {msg}",
    WrongOrigin(origin: &'a str) => "Cannot be called by {origin}",
    BadResponse(msg: &'a str) => "Bad response: {msg}",
    ConnectionChanged(msg: &'a str) => "Transaction account guard: {msg}",
    PrePublishHook(msg: &'a str) => "Pre-publication hook: {msg}",
    InvalidActionAccount(name: &'a str) => "Invalid action account: {name}",
    // (Why a claim was not taken, in the words of `packed_claim`. Added
    // last: the codes of the errors above are as they were.)
    BadClaim(why: String) => "Claim refused: {why}",
}
