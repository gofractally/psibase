use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>

    Unauthorized(msg: &'a str) => "Unauthorized: {msg}",
    InvalidAccountName(msg: &'a str) => "Invalid account name: {msg}",
    InvalidLevel(msg: &'a str) => "Not a level: {msg}",
    BadAnswer(msg: String) => "The shared-account service's answer: {msg}",
    Refused(msg: String) => "{msg}",
    NotThisService(msg: &'a str) => "Not an action of the shared-account service: {msg}",
}
