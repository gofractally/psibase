//! auth-delg's client plugin: see the interface (`auth-delg-client-api`).
//!
//! ONE PLACE HOLDS THE RULE OF A NAME: `name_rule()`, the facts. What
//! `new_account` refuses before it sends is decided from those facts
//! (`refusal`) and from nothing else, so the page that reads the facts and
//! the plugin that checks a name cannot disagree.
//!
//! The owned-account role pieces are an example of how an auth service
//! joins the role system; they are not meant for everyday use.

pub use auth_delg_client_api as api;

use api::{ApiHandler, Created, NameRule};
use psibase_client_plugin::{envelope, host, kind, Error, Result};
use psibase_names::account_number_from_str;
use std::cell::RefCell;

struct AuthDelegate;

/// `accounts::NewAccountMode::requireNew` (Accounts.hpp): a name that
/// exists is refused by the chain, never matched or kept.
pub const REQUIRE_NEW: u8 = 2;

/// THE RULE, AS THE SERVICES ENFORCE IT TODAY on
/// `auth-delg::newAccount` -> `accounts::newAccount` (the sender there is
/// auth-delg, and the name is not preapproved):
///
/// - at least 8 characters (Accounts.cpp `MIN_ALLOWED_ACCOUNT_LENGTH`), at
///   most 24 (the longest name an account can have, as Accounts and the
///   broker have it);
/// - `a-z`, `0-9` and `-` (AccountNumber.hpp);
/// - the first character may be a letter OR A DIGIT: only a hyphen cannot
///   be first (the compression gives such a name no number), so it is
///   among what a name may not start with, beside the reserved `x-`
///   (Accounts.cpp);
/// - a hyphen cannot be last (Accounts.cpp), and two hyphens cannot stand
///   in a row (the compression);
/// - no digit is required.
pub fn name_rule() -> NameRule {
    NameRule {
        min: 8,
        max: 24,
        allowed: "abcdefghijklmnopqrstuvwxyz0123456789-".to_string(),
        firstLetter: false,
        lastHyphen: false,
        digit: false,
        reserved: vec!["x-".to_string(), "-".to_string()],
        doubleHyphen: false,
    }
}

/// Why `name` cannot be a new account's name by the facts of `rule`, in
/// words; none: the facts allow it.
pub fn refusal(rule: &NameRule, name: &str) -> Option<String> {
    let length = name.chars().count();
    if let Some(c) = name.chars().find(|c| !rule.allowed.contains(*c)) {
        return Some(format!(
            "An account name may not have the character \"{c}\". It is made of the letters a to z, the digits 0 to 9 and the hyphen."
        ));
    }
    if length > rule.max as usize {
        return Some(format!(
            "An account name must have at most {} characters. \"{name}\" has {length}.",
            rule.max
        ));
    }
    if let Some(prefix) = rule.reserved.iter().find(|p| name.starts_with(p.as_str())) {
        return Some(format!("An account name may not start with \"{prefix}\"."));
    }
    if length < rule.min as usize {
        return Some(format!(
            "An account name must have at least {} characters. \"{name}\" has {length}.",
            rule.min
        ));
    }
    if rule.firstLetter && !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Some("An account name must start with a letter.".to_string());
    }
    if !rule.lastHyphen && name.ends_with('-') {
        return Some("An account name may not end with a hyphen.".to_string());
    }
    if !rule.doubleHyphen && name.contains("--") {
        return Some("An account name may not have two hyphens in a row.".to_string());
    }
    if rule.digit && !name.contains(|c: char| c.is_ascii_digit()) {
        return Some("An account name must have a digit.".to_string());
    }
    None
}

/// WHO MAY CALL `new_account`: THIS APP'S OWN VIEW (`auth-delg/view`),
/// under this app's own origin. That admits two askers and no more:
/// auth-delg's own page (it has none today), and the dock asking on the
/// person's press ("New account" in Home).
///
/// A PLUGIN CANNOT TELL THE DOCK FROM ITS OWN PAGE. The dock's one way of
/// asking a plugin is the broker's `request` (rust/psibase_broker/src/wasm.rs),
/// which sends the ask as the app's own view (`request_as(&view_address(&app),
/// &app, ..)`): nothing on it says Home. The dock is trusted to ask only
/// on the person's press; every ask of a plugin by the dock relies on
/// that, and so does this.
///
/// Another app's page or plugin (Home's plugin included) arrives under
/// its own name or its own origin, and is refused with nothing sent.
pub fn may_create(origin: &str, sender: &str, service: &str) -> bool {
    origin == service && envelope::is_view(sender) && envelope::app_of(sender) == service
}

/// The packed arguments of `auth-delg::newAccount(name, owner, mode)`:
/// the two accounts' numbers and `requireNew`.
pub fn new_account_action(name: &str, owner: &str) -> Result<Vec<u8>> {
    let number = |account: &str| {
        Some(account_number_from_str(account))
            .filter(|n| *n != 0 && n & 0xff == 0)
            .ok_or_else(|| Error::new(format!("\"{account}\" is not an account name.")))
    };
    Ok(psio::to_pssz(&(number(name)?, number(owner)?, REQUIRE_NEW)))
}

thread_local! {
    /// THE PLUGIN'S PENDING STATE: the names whose making this plugin sent
    /// and has not been answered about.
    static CREATING: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

impl ApiHandler for AuthDelegate {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn name_rule(&self) -> Result<NameRule> {
        Ok(name_rule())
    }

    async fn new_account(&self, name: String) -> Result<Created> {
        if !may_create(&host::origin(), &host::sender(), &host::service()) {
            return Err(Error::new("Another app may not create an account for you."));
        }
        // THE OWNER IS THE PERSON IN USE, as the host says who that is.
        let owner = host::user();
        if owner.is_empty() {
            return Err(Error::of(
                kind::NOT_SIGNED_IN,
                "Sign in to create an account.",
            ));
        }
        if let Some(why) = refusal(&name_rule(), &name) {
            return Err(Error::new(why));
        }
        let action = new_account_action(&name, &owner)?;
        if CREATING.with(|c| c.borrow().contains(&name)) {
            return Err(Error::new(format!(
                "The account {name} is being created. Wait for it to finish."
            )));
        }
        // PENDING, from here until the transaction is answered.
        CREATING.with(|c| c.borrow_mut().push(name.clone()));
        let mut transaction = host::transaction();
        transaction.add("newAccount", action);
        let sent = transaction.submit().await;
        CREATING.with(|c| c.borrow_mut().retain(|n| *n != name));
        match sent {
            Ok(_) => Ok(Created { account: name }),
            // The chain's own refusal of a name that exists, said to a person.
            Err(refused) if refused.text().contains("account already exists") => Err(Error::of(
                refused.kind(),
                format!("The name {name} is already taken. Choose another."),
            )),
            Err(refused) => Err(refused),
        }
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&AuthDelegate, &m.method, &m.body).await },
}
