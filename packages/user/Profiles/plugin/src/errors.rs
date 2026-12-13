use psibase::plugin_error;

plugin_error! {
    pub ErrorType
    ContactNotFound(account: String) => "Contact not found: {account}",
    InvalidAccountNumber(account: String) => "Invalid account name: {account}",
    NoUserLoggedIn() => "Not logged in",
    NoAccountFound(account: String) => "No account found: {account}",
    ContactAlreadyExists(account: String) => "Contact already exists: {account}",
    PictureIsAFile() => "A picture is a file of your own files now. Set or remove it in the Profile app.",
}
