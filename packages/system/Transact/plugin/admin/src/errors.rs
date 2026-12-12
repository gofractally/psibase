use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>
    NotLoggedIn(msg: &'a str) => "Requires a logged-in user: {msg}",
    TransactionError(msg: String) => "Transaction error: {msg}",
    ClaimProofMismatch => "Number of proofs does not match number of claims",
    BadResponse(msg: &'a str) => "Bad response: {msg}",
    ConnectionChanged(msg: &'a str) => "Transaction account guard: {msg}",
    // (The supervisor reads these words, "was signed elsewhere a moment
    // ago", to sign the transaction again, once: supervisor.ts
    // `signedElsewhere`. A person who reads them is told what to do.)
    SignedElsewhere(account: &'a str) => "Another transaction of {account} was signed elsewhere a moment ago: try again.",
    MaybeApplied(account: &'a str) => "This transaction of {account} was sent before and may have been applied: look at the account before you try again.",
}
