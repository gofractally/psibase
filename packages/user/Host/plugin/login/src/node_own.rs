//! THE NODE'S OWN SERVICES ARE NO APPS (gofractally/psibase#3386).
//!
//! A name that begins `x-` is one of the node's own services (`x-admin`,
//! `x-events`, ...): every node serves them itself, at a host of their own.
//! NO ACCOUNT IS LOGGED IN TO ONE, AND NONE IS ADOPTED FOR ONE: the network
//! is asked nothing, no key is imported, nothing is signed, no cookie is
//! asked for at its host and nothing is recorded. The sign-in pages refuse
//! such a name before they ask this plugin; this is the plugin's own
//! refusal, whoever asks it and whichever name it is told.
//!
//! LEAVING ONE IS NOT REFUSED (a log-out, a disconnect, the forgetting of an
//! account): a device that was led into one before this refusal gets out of
//! it that way.
//!
//! This file names nothing else of the plugin.

/// The words of the refusal where `app` is one of the node's own services;
/// nothing where it is an app. A name that only has `x-` in it, or that
/// begins with `x` and no hyphen, is an app's.
pub fn refused(app: &str) -> Option<String> {
    app.starts_with("x-")
        .then(|| format!("{app} is not an app an account can sign in to. Nothing was changed."))
}
