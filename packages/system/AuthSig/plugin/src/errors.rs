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
    NotSignedIn(msg: String) => "Not signed in: {msg}",
}
