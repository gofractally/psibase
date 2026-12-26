use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>

    CryptoError(msg: String) => "Crypto error: {msg}",
    Unauthorized(msg: String) => "Unauthorized: {msg}",
    JsonDecodeError(msg: String) => "JSON decode error: {msg}",
    KeyNotFound(msg: &'a str) => "Key not found: {msg}",
    InsufficientPermissions(privileged_action: String) => "Insufficient access for {privileged_action}",
    InvalidAccountName(msg: &'a str) => "Invalid account name: {msg}",
    RecordNotRead(msg: String) => "The account's record cannot be read: {msg}",
    CheckersNotRead(msg: String) => "The node's list of this chain's checkers cannot be read: {msg}",
    // The service said that whoever asks may not be told (a partner's list
    // is answered to the partner's own session alone). The KIND is this
    // error's number; the words are for a person, the one sentence of the
    // record's reader, with the account that was asked about. The service's
    // own sentence is not in them.
    NotSignedIn(account: String) { auth_sig_record::not_signed_in_as(account) },
    // One of the three reads of auth-sig's own page (`queries.get-status`,
    // `get-partner-accounts`, `get-partner-requests`) was asked by another
    // app (gofractally/psibase#3383). The words are for whoever builds that
    // app, with the method it asked; nothing was read for it.
    NotOwnPage(method: &'a str) {
        format!(
            "{method} is for auth-sig's own page (the account's sign-in and security): no other \
             app is answered"
        )
    },
}
