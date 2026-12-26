use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>
    AccountNotFound(account: &'a str) => "Account not found: {account}",
    ClaimProofMismatch => "Number of proofs does not match number of claims",
    BadResponse(msg: &'a str) => "Bad response: {msg}",
    InvalidActionAccount(name: &'a str) => "Invalid action account: {name}",
    NoHead(why: String) => "The node did not say what its head block is ({why}): no sign-in was signed.",
    ProofLimit(words: String) => "{words}: no sign-in was signed.",
    // (Why the auth plugin's claim was not taken, in the words of
    // `packed_claim`. Added last: the codes above are as they were.)
    BadClaim(why: String) => "{why}: no sign-in was signed.",
}
