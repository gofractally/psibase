use psibase::plugin_error;

plugin_error! {
    pub ErrorType
    QueryResponseParseError(msg: String) => "Query response parsing error: {msg}",
    QueryAuthError(msg: String) => "Query auth error: {msg}",
    LogoRefused(why: String) => "That file is not set as the logo: {why}",
}
