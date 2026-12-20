//! An app's names for the kinds of account it keeps for people.
//!
//! An app that holds tokens for people (an exchange, an auction, a bridge)
//! keeps them in accounts of kinds of its own, which the ledger knows by a
//! number: an address there is `{trustee, beneficiary, kind, tag}`. What a
//! kind is CALLED is the app's own to say, so the wallet's client plugin
//! asks the app's client plugin, through the broker like any call between
//! plugins:
//!
//! ```text
//! account_kinds() -> [AccountKind { kind, name }]
//! ```
//!
//! This is a CONVENTION, optional for a plugin, like [`crate::card`] and
//! [`crate::coin`]: a method named `account_kinds`, no arguments, declared
//! in the plugin's own interface with this module's [`AccountKind`]. A
//! plugin that has none answers the call with an error (an unknown
//! method), and the wallet says "Held by" the app and no number of a kind.
//!
//! - `kind`: the kind of the address, as the app's service gives it.
//! - `name`: what the app calls an account of that kind, as a person reads
//!   it ("Auction account", "Trading balance"): plain text, at most
//!   [`NAME_MAX`] characters. At most [`KINDS_MAX`] kinds.
//!
//! # The rules of the form
//!
//! THE PLUGIN'S SIDE ([`answer`]). It names kinds, never accounts:
//!
//! - NO QUERY: the answer is made of the plugin's own code. The plugin
//!   asks its host nothing for it.
//! - ANSWERED THE SAME TO EVERY CALLER, with no question to anybody.
//! - WHAT THE CALLER'S ACCOUNT IS: today a plugin that is called runs as
//!   the person who is signed in. A PLUGIN MUST NOT USE IT here: the
//!   rules, and why, are [`crate::coin`]'s.
//!
//! THE WALLET'S SIDE ([`ask`], [`read`]). A name is the app's own CLAIM:
//! the wallet writes it UNDER the app's account name as the wallet itself
//! writes that, never larger than it and never in its place. It is cut at
//! [`NAME_MAX`] characters as text with its control characters taken out;
//! a name with a character that is not shown, or that turns the text
//! around it ([`crate::plain::hidden`]), is no name. Two kinds with one
//! name are shown as they are (the app's own confusion), never merged.

use crate::{Error, Remote, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The method's name: no arguments, the result a list of [`AccountKind`].
pub const METHOD: &str = "account_kinds";

/// How many kinds an app names, at most.
pub const KINDS_MAX: usize = 16;

/// How long a kind's name is at most: in Unicode scalar values.
pub const NAME_MAX: usize = 32;

/// How long the wallet waits for an app's plugin, in milliseconds.
pub const WAIT_MS: u64 = crate::coin::WAIT_MS;

/// What an app calls one kind of the accounts it keeps for people.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AccountKind {
    /// The kind of the address, as the app's service gives it.
    pub kind: u8,
    /// What the app calls an account of that kind: plain text, at most
    /// [`NAME_MAX`] characters.
    pub name: String,
}

/// What a plugin's method `account_kinds` returns: the kinds in `kinds`,
/// each with its name.
///
/// REFUSED, and not cut or left out (a plugin that makes one is told by
/// its own tests): more than [`KINDS_MAX`] kinds; one kind named twice; a
/// name that is not what a reader shows as it is given
/// ([`crate::plain::line`]: over [`NAME_MAX`] characters, a control
/// character, a hidden one, spaces around it, nothing shown).
pub fn answer<'a>(kinds: impl IntoIterator<Item = (u8, &'a str)>) -> Result<Vec<AccountKind>> {
    let mut named: Vec<AccountKind> = Vec::new();
    for (kind, name) in kinds {
        if named.iter().any(|other| other.kind == kind) {
            return Err(Error::new(format!(
                "account_kinds: the kind {kind} is named twice"
            )));
        }
        if crate::plain::line(name, NAME_MAX).as_deref() != Some(name) {
            return Err(Error::new(format!(
                "account_kinds: the name of the kind {kind} is not plain text of at most {NAME_MAX} characters"
            )));
        }
        named.push(AccountKind {
            kind,
            name: name.to_string(),
        });
    }
    if named.len() > KINDS_MAX {
        return Err(Error::new(format!(
            "account_kinds: more than {KINDS_MAX} kinds"
        )));
    }
    Ok(named)
}

/// What a reader shows of what an app's plugin answered. It trusts
/// nothing of it:
///
/// - more than [`KINDS_MAX`] kinds: refused WHOLE (the app names none);
/// - a name is taken through [`crate::plain::line`]: cut at [`NAME_MAX`]
///   characters, its control characters out; a name that is no line there
///   (a hidden character, nothing shown) leaves its kind without a name;
/// - a kind named twice has the name it was given first;
/// - two kinds with one name stay two.
pub fn read(answered: Vec<AccountKind>) -> Vec<AccountKind> {
    if answered.len() > KINDS_MAX {
        return Vec::new();
    }
    let mut seen: Vec<u8> = Vec::new();
    let mut named: Vec<AccountKind> = Vec::new();
    for AccountKind { kind, name } in answered {
        if seen.contains(&kind) {
            continue;
        }
        seen.push(kind);
        if let Some(name) = crate::plain::line(&name, NAME_MAX) {
            named.push(AccountKind { kind, name });
        }
    }
    named
}

/// The wallet's side: asks the client plugin of the app `app` what it
/// calls its kinds of account. NOTHING IS PASSED. A failure is "this app
/// names none", whatever it was.
///
/// ASKED ON THE WALLET'S OWN, OUTSIDE EVERY VIEW'S CALL, whichever task
/// asks, for the reason `coin::ask` gives: the asked plugin is any
/// account's code, and a host signs, shows a view and contacts an outside
/// host only for a view's open call at the root of the chain.
pub async fn ask(app: &str) -> Result<Vec<AccountKind>> {
    let answer = Remote::to(app.to_string())
        .on_its_own()
        .timeout(WAIT_MS)
        .call_raw(METHOD, psio::to_pssz(&()))
        .await?;
    let kinds: Vec<AccountKind> = psio::from_pssz(&answer)
        .map_err(|_| Error::new("account_kinds: the answer is not a list of kinds"))?;
    Ok(read(kinds))
}

/// A plugin's own test of its kinds: the form's rules, held by a played
/// host.
#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
pub mod testing {
    use super::*;
    use crate::rt::Dispatcher;

    /// Asks the plugin of `service` (a module's `__dispatcher`) for its
    /// kinds as a wallet's plugin would, three times as
    /// [`crate::coin::testing::asked`] does. Ok: the kinds, the same all
    /// three times and each as a reader shows it. Err, with the rule that
    /// is broken: the plugin sent something while it answered; it did not
    /// answer at once; its answer differs with who is signed in or who
    /// asks; it failed; a reader would show another list than it gave.
    ///
    /// It leaves the module as new ([`crate::rt::testing::reset`]).
    pub fn asked(
        dispatcher: Dispatcher,
        service: &str,
    ) -> core::result::Result<Vec<AccountKind>, String> {
        let body = psio::to_pssz(&());
        let answer = crate::coin::testing::same_to_all(dispatcher, service, METHOD, &body)
            .map_err(|broken| format!("account_kinds: {broken}"))?
            .ok_or("account_kinds: the plugin answered with a failure")?;
        let kinds: Vec<AccountKind> = psio::from_pssz(&answer)
            .map_err(|_| "account_kinds: the answer is not a list of kinds".to_string())?;
        if read(kinds.clone()) != kinds {
            return Err(
                "account_kinds: a reader shows another list than the plugin gave".to_string(),
            );
        }
        Ok(kinds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(kind: u8, name: &str) -> AccountKind {
        AccountKind {
            kind,
            name: name.to_string(),
        }
    }

    #[test]
    fn the_builder_names_kinds_and_refuses_what_a_reader_would_not_show_as_given() {
        assert_eq!(
            answer([(16, "Auction account"), (17, "Trading balance")]).unwrap(),
            [kind(16, "Auction account"), kind(17, "Trading balance")]
        );
        assert_eq!(answer([]).unwrap(), []);
        // Two kinds with one name are the app's own business.
        assert!(answer([(1, "Balance"), (2, "Balance")]).is_ok());
        for wrong in [
            vec![(1, "A"), (1, "B")],
            vec![(1, "")],
            vec![(1, " Auction")],
            vec![(1, "Auction\naccount")],
            vec![(1, "Auction\u{202E}account")],
            vec![(1, "a name of thirty-three characters")],
        ] {
            assert!(answer(wrong.clone()).is_err(), "{wrong:?}");
        }
        let many: Vec<(u8, &str)> = (0..=KINDS_MAX as u8).map(|kind| (kind, "Kind")).collect();
        assert!(answer(many[..KINDS_MAX].to_vec()).is_ok());
        assert!(answer(many).is_err());
    }

    #[test]
    fn a_reader_cuts_a_name_drops_a_hidden_one_and_never_merges_two_kinds() {
        assert_eq!(
            read(vec![
                kind(16, "Auction\taccount "),
                kind(17, "Trading\u{202E}ecnalab"),
                kind(18, &"x".repeat(40)),
                kind(16, "Another name for sixteen"),
                kind(17, "Trading balance"),
                kind(19, "Balance"),
                kind(20, "Balance"),
                kind(21, ""),
            ]),
            [
                kind(16, "Auctionaccount"),
                kind(18, &"x".repeat(NAME_MAX)),
                kind(19, "Balance"),
                kind(20, "Balance"),
            ]
        );
        // More kinds than an app names: none of them is shown.
        let many: Vec<AccountKind> = (0..=KINDS_MAX as u8).map(|k| kind(k, "Kind")).collect();
        assert_eq!(read(many[..KINDS_MAX].to_vec()).len(), KINDS_MAX);
        assert_eq!(read(many), []);
    }
}
