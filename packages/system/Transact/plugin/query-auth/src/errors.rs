use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>
    BadResponse(msg: &'a str) => "Bad response: {msg}",
}
