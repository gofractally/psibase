use psibase::plugin_error;

plugin_error! {
    pub ErrorType
    QueryResponseParseError(msg: String) => "Query response parsing error: {msg}",
    BillingTokenNotSet => "Billing token has not been configured",
    SymbolDoesNotExist => "Symbol does not exist",
    InvalidAccount(name: String) => "Not an account name: {name}",
    NotSignedIn => "Sign in first",
    SymbolNotHeld(symbol: String) => "You do not hold the symbol {symbol}, or it is already on a token",
    NoSymbolOnToken(token: u32) => "Token {token} has no symbol",
    InvalidPrice(price: String) => "Not a price: {price}"
}
