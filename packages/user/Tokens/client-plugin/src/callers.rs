//! Who may call each method of the interface.
//!
//! The broker carries a message from any plugin to any other, and stamps
//! it: `host::sender()` is who sent THIS message (`<app>/view` for one of
//! an app's views, `<app>` for that app's plugin, `host` for the broker),
//! `host::origin()` the app whose view started the chain of messages it
//! belongs to. Who may ask what of the wallet is the wallet's to check,
//! here, by both stamps.
//!
//! The classes, in short:
//! - the broker ([`Caller::Host`]);
//! - the wallet's own view ([`Caller::OwnView`]): every command, every
//!   setting, every read of what the account holds, did or decided;
//! - another app's plugin for that app's own page ([`Caller::OtherApp`]):
//!   what is about the PERSON (their balances, their accepted tokens, a
//!   payment of theirs), by the person's grant or a question to them;
//! - another app's plugin reading its own data ([`Caller::OwnData`]):
//!   the addresses that app's own account is a party of, without asking
//!   and whatever page began the chain;
//! - anyone ([`Caller::Anyone`]): what is public.
//!
//! Every method of the interface has ONE class ([`Caller`]), written in
//! [`CALLERS`]; a message is held to its method's class before the method
//! runs ([`check`], from the dispatcher), and a method that has no class
//! is not answered. The test `tests/callers.rs` holds the table to the
//! interface: a method added without a class fails it.

use psibase_client_plugin::{envelope, host, Error, Result};

/// Who a method answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// The broker itself.
    Host,
    /// The wallet's own view, asking for itself: the sender of the
    /// message is a view of this app AND the chain of messages began in
    /// this app. Not the wallet's view's request passed on by a plugin
    /// the wallet called while serving it (that message's sender is the
    /// other plugin), and not another app's plugin.
    OwnView,
    /// Another app's plugin acting for that app's own page: the sender is
    /// a plugin, not this app's, AND the chain of messages began in that
    /// same app. A plugin that was called by a third app's plugin on the
    /// way is not it. What such a method then answers is the method's
    /// own rule (a grant the person gave that app, or a question put to
    /// the person).
    OtherApp,
    /// Another app's plugin reading ITS OWN DATA: the sender is a plugin,
    /// not this app's; WHICH page began the chain of messages is not
    /// asked. What such a method answers is only about addresses of which
    /// the SENDER's own account is a party (their trustee or their
    /// beneficiary): the sender is the broker's stamp, never an argument,
    /// and the method reads by it ([`own_data_app`]), so there is nothing
    /// in the answer that the asking app's own service does not hold
    /// already. No grant and no question: what an app does with its own
    /// rows, and for which page it reads them, is that app's affair.
    /// Anything about somebody else's addresses (the person's own
    /// balances among them) is NOT this: it is `OtherApp`, under the
    /// person's grant.
    OwnData,
    /// WHO MAY OPEN A LIVE QUERY (`live`): the wallet's own view
    /// ([`Caller::OwnView`]), or another app's plugin (the sender is a
    /// plugin, not this app's: as [`Caller::OwnData`]). No view of another
    /// app, not the broker, not the wallet's own plugin. This lets a
    /// query be OPENED and nothing more: what each field of the schema
    /// answers, and to whom, is that field's own rule (`live::Root`),
    /// which is the rule of the call the field is (the own view's reads
    /// to the own view alone; an app's own rows by the broker's stamp;
    /// the person's balances under the person's grant).
    Live,
    /// Anybody the broker carries a message from: the answer is public.
    Anyone,
}

use Caller::{Anyone, Host, Live, OtherApp, OwnData, OwnView};

/// Every method of the interface (`tokens_client_api::api`), in its
/// order, with who it answers.
pub const CALLERS: &[(&str, Caller)] = &[
    ("login", Host),
    // ---- reads ----
    ("summary", OwnView),
    // The landing page's plugin, for its own page (`card`'s own check
    // says which app).
    ("card", OtherApp),
    ("balances", OwnView),
    ("waiting", OwnView),
    ("held_for_me", OwnView),
    ("token", Anyone),
    ("token_stats", Anyone),
    ("find_token", Anyone),
    ("pql", OwnView),
    // A live query: opened by the wallet's own view or by another app's
    // plugin; each field then answers by its own rule (`live::Root`).
    ("live", Live),
    ("issued_tokens", OwnView),
    ("acceptance_state", OwnView),
    ("history", OwnView),
    ("permissions", OwnView),
    ("requests", OwnView),
    ("profile_of", OwnView),
    // ---- display-ready ----
    ("home", OwnView),
    ("accounts", OwnView),
    ("groups", OwnView),
    ("figures", OwnView),
    ("waiting_rows", OwnView),
    ("activity", OwnView),
    ("token_history", OwnView),
    ("address_history", OwnView),
    ("address_at", OwnView),
    ("holders", OwnView),
    ("holder", OwnView),
    ("form", OwnView),
    ("place", OwnView),
    ("amount_typed", OwnView),
    ("link", OwnView),
    ("link_to", OwnView),
    ("link_back", OwnView),
    ("liveness", OwnView),
    // ---- commands ----
    ("send", OwnView),
    ("accept", OwnView),
    ("decline", OwnView),
    ("cancel", OwnView),
    ("accept_all", OwnView),
    ("accept_all_form", OwnView),
    ("withdraw", OwnView),
    ("deposit", OwnView),
    ("deposit_for", OwnView),
    ("burn", OwnView),
    ("set_token_state", OwnView),
    ("accept_token", OwnView),
    // ---- the issuer's ----
    ("create", OwnView),
    ("create_with", OwnView),
    ("create_named", OwnView),
    ("set_issuer_name", OwnView),
    ("create_proxied", OwnView),
    ("allow_holder", OwnView),
    ("deny_holder", OwnView),
    ("forget_holder", OwnView),
    ("mint", OwnView),
    ("take", OwnView),
    ("freeze", OwnView),
    ("set_proxies", OwnView),
    ("give_up_proxy", OwnView),
    ("cancel_token", OwnView),
    ("sweep", OwnView),
    ("set_flag", OwnView),
    ("set_history", OwnView),
    ("set_icon", OwnView),
    ("remove_icon", OwnView),
    // ---- sub-accounts, escrows ----
    ("sub_accounts", OwnView),
    ("sub_accounts_of", OwnView),
    ("create_sub_account", OwnView),
    ("sub_deposit", OwnView),
    ("sub_withdraw", OwnView),
    ("sub_move", OwnView),
    ("set_offer", OwnView),
    ("transfer", OwnView),
    ("set_order", OwnView),
    ("set_up_escrow", OwnView),
    ("custody", OwnView),
    // ---- on this device ----
    ("watch", OwnView),
    ("allow", OwnView),
    ("revoke", OwnView),
    ("payment_permissions", OwnView),
    ("revoke_payment", OwnView),
    ("decisions", OwnView),
    ("request", OwnView),
    ("decide", OwnView),
    ("decide_standing", OwnView),
    // The app that asked withdraws its own request.
    ("cancel_request", OtherApp),
    ("readers", OwnView),
    ("forget_reader", OwnView),
    // ---- for other apps' plugins ----
    // The read grant: asked for, and the reads under it.
    ("request_read", OtherApp),
    ("acceptance", OtherApp),
    ("acceptances", OtherApp),
    ("balances_of_user", OtherApp),
    ("issued_by_user", OtherApp),
    ("balance_of_user", OtherApp),
    ("sources_of_user", OtherApp),
    // A standing permission: asked for, used, read, given up.
    ("pay", OtherApp),
    ("my_permission", OtherApp),
    ("give_up", OtherApp),
    ("request_permission", OtherApp),
    // An action of the wallet's in the asking app's transaction.
    ("request_payment", OtherApp),
    ("request_payments", OtherApp),
    ("to_units", Anyone),
    ("to_decimal", Anyone),
    ("accept_into", OtherApp),
    // The network's resource app (each says which app in its own check).
    // A refill moves the person's funds: for the resource app's own page.
    ("refuel", OtherApp),
    // ---- an app's own data: the addresses the sender is a party of ----
    // The first movement into the fuel the resource app holds for the
    // account: the sender's own address, read with the sender as trustee.
    ("first_fuel", OwnData),
    // What the asking app holds for the account in one token: the node
    // is asked for the sender's rows alone.
    ("held_by_app", OwnData),
    // The account's transfers the asking app took part in: kept from the
    // account's history by the sender's own number, and nothing else of
    // that history.
    ("transfers_with_app", OwnData),
    // ---- the person's own list, on this device ----
    ("name_token", OwnView),
    ("move_token", OwnView),
    ("move_issuer", OwnView),
    ("group_by_issuer", OwnView),
    ("fold_issuer", OwnView),
];

/// The class of a method; none: it has none, and is not answered.
pub fn class_of(method: &str) -> Option<Caller> {
    CALLERS
        .iter()
        .find(|(name, _)| *name == method)
        .map(|(_, class)| *class)
}

/// Whether a message stamped `sender` and `origin` is of `class`, for the
/// plugin of `service`. THE ONE RULE: everything that asks who is calling
/// asks it here.
pub fn is(class: Caller, sender: &str, origin: &str, service: &str) -> bool {
    match class {
        Host => sender == envelope::HOST,
        OwnView => origin == service && sender == envelope::view_address(service),
        OtherApp => {
            sender != service
                && sender != envelope::HOST
                && envelope::valid_app(sender)
                && origin == sender
        }
        OwnData => sender != service && sender != envelope::HOST && envelope::valid_app(sender),
        Live => is(OwnView, sender, origin, service) || is(OwnData, sender, origin, service),
        Anyone => true,
    }
}

/// Why a message stamped `sender` and `origin` is not one of `class`, for
/// `method` of the plugin of `service`, in words; `None`: it is one.
pub fn refusal(
    class: Caller,
    method: &str,
    sender: &str,
    origin: &str,
    service: &str,
) -> Option<String> {
    if is(class, sender, origin, service) {
        return None;
    }
    let app = envelope::app_of(sender);
    let from_a_plugin =
        sender != envelope::HOST && !envelope::is_view(sender) && !sender.is_empty();
    Some(match class {
        Host => format!("only the broker sends a plugin `{method}`"),
        OwnView if !from_a_plugin || app == service => format!(
            "the wallet's `{method}` is asked on the wallet's own page, by its own view"
        ),
        OwnView => format!(
            "{app} may not call the wallet's `{method}`: it is for the wallet's own page. Another app asks through the methods meant for it, and the person decides"
        ),
        OtherApp if !from_a_plugin || app == service => {
            format!("the wallet's `{method}` is for another app's plugin to ask, for its own page")
        }
        OtherApp => format!(
            "{app} may not ask the wallet's `{method}` on a request {origin} began: an app asks the wallet for its own page only"
        ),
        OwnData => format!(
            "the wallet's `{method}` tells an app's plugin what that app's own account holds: it is for another app's plugin to ask"
        ),
        Live => format!(
            "the wallet's `{method}` is opened by the wallet's own view, or by another app's plugin"
        ),
        Anyone => unreachable!("anyone is answered"),
    })
}

/// Holds the message the running task serves to `method`'s class: what
/// the dispatcher does before the method's arguments are read. A method
/// without a class is no method.
pub fn check(method: &str) -> Result<()> {
    let Some(class) = class_of(method) else {
        return Err(Error::unknown_method(method));
    };
    held_to(class, method)
}

/// Holds the message the running task serves to `class`: the failure
/// `not-the-caller` where it is not of it.
pub fn held_to(class: Caller, method: &str) -> Result<()> {
    match refusal(
        class,
        method,
        &host::sender(),
        &host::origin(),
        &host::service(),
    ) {
        None => Ok(()),
        Some(why) => Err(Error::of(crate::api::NOT_THE_CALLER, why)),
    }
}

/// Whether the running task serves the wallet's own view.
pub fn own_view() -> bool {
    is(OwnView, &host::sender(), &host::origin(), &host::service())
}

/// The other app whose plugin the running task serves, for its own page:
/// its name. `None`: the caller is not one.
pub fn other_app() -> Option<String> {
    let sender = host::sender();
    is(OtherApp, &sender, &host::origin(), &host::service()).then_some(sender)
}

/// The app whose plugin the running task serves and whose OWN DATA it may
/// be told ([`Caller::OwnData`]), whatever page began the chain: its
/// name, which is its account's. A method of that class reads with THIS
/// as the trustee or the beneficiary of every address it answers about,
/// and takes no argument in its place. `None`: the sender is no other
/// app's plugin.
pub fn own_data_app() -> Option<String> {
    let sender = host::sender();
    is(OwnData, &sender, &host::origin(), &host::service()).then_some(sender)
}
