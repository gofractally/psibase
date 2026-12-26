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
}
