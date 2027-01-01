//! The one message that crosses a module's boundary, in either direction.

use crate::names::AccountNumber;
use psio::{PsszPack, PsszUnpack};

/// Every message between a client plugin, a view and the broker.
///
/// - A **request** has `request != 0` and no `in_reply_to`; it is answered.
/// - A **notification** (an event) has `request == 0` and no `in_reply_to`.
/// - A **reply** has `in_reply_to`; its `method` is [`OK`], [`ERROR`] (the
///   body is the packed text of the failure) or [`NEXT`] (an item of a
///   stream; more follow).
///
/// `from` is written by the broker, never believed from a module. `to` is a
/// service name (that app's client plugin), [`HOST`] (the broker's own
/// services) or [`VIEWS`] (the sending plugin's own views).
///
/// The last three members are additions to the seven of the design:
/// optional, at the end, so an older reader skips them.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Envelope {
    /// Which start of which module this message is for (in) or from (out).
    pub instance: u64,
    pub request: u64,
    pub in_reply_to: Option<u64>,
    pub from: String,
    pub to: String,
    pub method: String,
    pub body: Vec<u8>,
    /// Out: the incoming request the sending task is serving, if any. The
    /// broker follows it to know which view a message is on behalf of.
    pub on_behalf_of: Option<u64>,
    /// In, written by the broker: the app whose view started the chain of
    /// requests this one belongs to.
    pub origin: Option<String>,
    /// Out, on a request from a plugin to another app's plugin: the
    /// accounts whose standing the sender lends the plugin it asks, for
    /// this one request and nothing after it. None lends nothing. Some
    /// holds 1 to [`crate::host::MAX_LENT`] different numbers, none of them
    /// 0 ([`crate::host::lent_out_of_bounds`]); Some of an empty list is
    /// refused, it is not "none".
    ///
    /// THE MOST IS HELD ON THE TYPE (`#[psio(max = 8)]`; the attribute
    /// takes a figure, and a test holds it to the constant): whoever
    /// unpacks an envelope is refused one that lends more, by psio, before
    /// any rule is looked at. That the list is not empty, names no 0 and
    /// names no account twice is the function's to say.
    ///
    /// THE SHAPE ONLY, so far: nothing in this crate writes it. Until a
    /// client carries the rule it stands for, a client MUST REFUSE, in
    /// words, an envelope that has it (not built at this commit: no client
    /// in the tree looks at the member, and one that only reads it and
    /// passes it by lets the list drop unseen). It is never delivered: the
    /// broker builds the envelope a module is handed, and that one has
    /// none.
    #[psio(max = 8)]
    pub lends: Option<Vec<AccountNumber>>,
}

/// The broker's own services.
pub const HOST: &str = "host";
/// The vault: where the user's keys are. Named here so that it can be
/// refused: no module may address it; only the broker has something sent
/// to it, and only the digest of a transaction it let through.
pub const VAULT: &str = "vault";
/// From a plugin: its own app's views.
pub const VIEWS: &str = "view";

pub const OK: &str = "ok";
pub const ERROR: &str = "error";
pub const NEXT: &str = "next";
/// From the broker, about a request that is open: the user is deciding
/// something it needs, in another app's view. Its requester's own wait
/// does not run from here on (the broker's does, and it answers in the
/// end); nothing else is to be done about it.
pub const HELD: &str = "held";
/// To the host, a notification: the sender no longer wants the answers of
/// a request of its own that is still open (a stream it let go of). The
/// body is that request's number, as the sender gave it.
pub const CANCEL: &str = "cancel";

/// The first message of an instance's life, from the broker. A message of
/// this name from anybody else never reaches a module's own code
/// ([`crate::rt::LOGIN_IS_THE_HOSTS`]).
pub const LOGIN: &str = "login";

/// The address of an app's view, as the broker stamps it in `from`.
pub fn view_address(service: &str) -> String {
    format!("{service}/view")
}

/// The app a `from` address belongs to: `tokens` for the plugin `tokens`
/// and for the view `tokens/view`.
pub fn app_of(address: &str) -> &str {
    address.split('/').next().unwrap_or(address)
}

pub fn is_view(address: &str) -> bool {
    address.ends_with("/view")
}

/// Whether `name` can be an app's: the rule by which the broker takes a
/// name for an app (`valid_app` in rust/psibase_broker, which this says
/// again for a plugin: keep the two the same). Lowercase letters, digits
/// and single hyphens, a letter first, no hyphen last, at most 24
/// characters (the longest an account's name is), not beginning `x-`. It is stricter than the chain's rule
/// for an account's name: an account whose name is not of this form has
/// no client plugin and no view on any host, so nothing a plugin keeps
/// for it can be used.
pub fn valid_app(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 24
        && bytes[0].is_ascii_lowercase()
        && bytes[bytes.len() - 1] != b'-'
        && !name.contains("--")
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && !name.starts_with("x-")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the broker's own test of its rule
    /// (`a_module_is_started_only_under_an_accounts_name`): the same answers.
    #[test]
    fn a_name_an_app_can_have_is_what_the_broker_takes_for_one() {
        for name in [
            "a/view",
            "tokens/view",
            "",
            "a/b",
            "Tokens",
            "tokens ",
            "-a",
            "a-",
            "1a",
            "a.b",
            "abcdefghijklmnopqrstuvwxy",
            "#ozfpdizuzqoya",
            "a--b",
            "a+1",
            "x-events",
            "x-admin",
            "x-",
        ] {
            assert!(!valid_app(name), "{name:?}");
        }
        for name in [
            "a",
            "tokens",
            "auth-sig",
            "x",
            "xa-b",
            "abcdefghij",
            "abcdefghijk",
            "abcdefghijklmnopqrstuvwx",
            "common-api",
            "a-b-c",
        ] {
            assert!(valid_app(name), "{name:?}");
        }
    }
}
