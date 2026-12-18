//! An app's card: what it says of itself on the user's landing page.
//!
//! The landing page is an app (`www`), and it shows the user's apps as
//! cards. What a card says is the app's own to say, so it asks each app's
//! client plugin, through the broker like any call between plugins:
//!
//! ```text
//! card() -> Card { title, lines, notice }
//! ```
//!
//! This is a CONVENTION, optional for a plugin: a method named `card`, no
//! arguments, declared in the plugin's own interface with this module's
//! [`Card`] as its result. A plugin that has none answers the call with an
//! error (an unknown method), and the landing page shows a plain card with
//! the app's name. It is the successor of the legacy `host:home/view`.
//!
//! - `title`: the app as a person names it ("Wallet").
//! - `lines`: one or two short lines of what matters now ("96.5000 psi",
//!   "2 transfers wait for you"). Not a list: a summary.
//! - `notice`: something the user should act on, or empty.
//!
//! A plugin answers `card` to its own app's view and to the landing page
//! (the caller the broker names [`LANDING`]), and to nobody else, WITHOUT
//! asking the user: it is the user's own summary, shown on the user's own
//! home, by the app the network itself serves as its landing page. Any
//! other app that wants the same data asks through the methods meant for
//! other apps, which the user decides about.
//!
//! The landing page asks again from time to time while it is shown (a
//! card is cheap: it is answered from what the plugin holds). A plugin
//! need do nothing for that; the event name `card_changed` is reserved
//! for a client that can carry one app's event to the landing page.

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The app that is the network's landing page: the caller a plugin answers
/// `card` to.
pub const LANDING: &str = "www";

/// The method's name.
pub const METHOD: &str = "card";

/// An app's card: what it says of itself on the user's landing page.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Card {
    /// The app as a person names it ("Wallet").
    pub title: String,
    /// One or two short lines of what matters now ("96.5000 psi", "2
    /// transfers wait for you"). Not a list: a summary.
    pub lines: Vec<String>,
    /// Something the user should act on, or empty.
    pub notice: String,
}

/// Whether the task that runs is serving a caller a card is for: the app's
/// own view, or the landing page's plugin.
/// What a module's runtime tells the host when the module's state changed
/// (a table was written), at most about once a block: a notification to
/// `host`, with no arguments. The broker passes it to the landing page's
/// plugin as `card_changed(app)`, from that app: the landing page asks
/// that app's card again then, and at no other time (and once when it
/// opens). Nothing polls.
pub const CHANGED: &str = "card_changed";

pub fn for_this_caller() -> bool {
    let sender = crate::host::sender();
    sender == LANDING
        || (crate::envelope::is_view(&sender) && crate::host::origin() == crate::host::service())
}
