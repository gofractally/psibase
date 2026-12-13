//! KEY NOTES, app `notes-y`: the SECOND app of the key roots demonstration.
//! It keeps nothing on the chain. It exists so that the same accounts have
//! another app, whose key is another key: what was sealed to an account's
//! key in `notes-x` cannot be opened here.

#[psibase::service(name = "notes-y")]
#[allow(non_snake_case)]
pub mod service {
    /// Does nothing: the app has no state.
    #[action]
    fn nothing() {}
}
