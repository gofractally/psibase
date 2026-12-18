use psibase::plugin_error;

plugin_error! {
    pub ErrorType<'a>
    InvalidAccountName => "Invalid account name",
    QueryError(msg: String) => "Graphql query error: {msg}",
    Unauthorized(msg: &'a str) => "Unauthorized: {msg}",
    NotThisService => "Not an action of auth-delg",
    NobodyAnswers(msg: String) => "{msg}",
}
