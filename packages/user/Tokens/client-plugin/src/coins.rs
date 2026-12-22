//! COINS, AND AN APP'S NAMES FOR ITS KINDS OF ACCOUNT
//! (gofractally/psibase#2848): what the wallet asks ANOTHER APP'S client
//! plugin, and what it keeps of the answers.
//!
//! A token is shown as a coin with two sides, which its ISSUER'S client
//! plugin draws (`psibase_client_plugin::coin`); and what an app calls an
//! account it keeps for a person ("Auction account") is the app's own to
//! say (`psibase_client_plugin::account_kinds`). Both forms' rules are in
//! those two modules. This is the wallet's side of them.
//!
//! WHO IS ASKED, AND WHEN. A plugin that is called runs as the person who
//! is signed in, so asking tells the asked app, on this device, that this
//! person's wallet showed its token. Therefore:
//!
//! - ONLY AN ISSUER THE PERSON HAS ACCEPTED A TOKEN OF is asked anything
//!   (they agreed to that issuer's terms: the acceptance is what lets its
//!   plugin be asked). Somebody who sends the person a token, or opens a
//!   row for them, makes no issuer be asked that was not asked before.
//! - A COIN is asked of such an issuer for its tokens that are in the
//!   person's list. Never for a token a link or a search names, never
//!   for a visitor.
//! - AN APP'S KINDS are asked of such an issuer, where it keeps a row of
//!   the token for the person. An app that merely holds something for
//!   the person (anybody can put a row there) is not asked.
//! - What is passed: the token's number and its name within its issuer
//!   (a coin), nothing (kinds). Never the account, a balance or a count.
//! - ONCE: an answer is kept on this device, by the NUMBER of the account
//!   it was asked for and the NUMBER of the app, and is not asked again.
//!   What failed (an account that is no app, an app with no plugin, a
//!   plugin without the method, a drawing that is not allowed) is not
//!   asked again while this plugin runs. `redraw_coin` forgets a token's
//!   coins, and they are asked once more. No clock anywhere.
//! - NOTHING WAITS FOR IT: a list is answered at once from what is kept;
//!   the asking is a task of its own, and the open queries are answered
//!   again when a coin comes.
//! - OUTSIDE EVERY VIEW'S CALL: the ask names no request this plugin is
//!   serving (the forms' own `ask` sends it so, whichever task asks). A
//!   host signs a transaction, brings a view to the front and contacts an
//!   outside host only for a view's open call at the root of the chain of
//!   requests, and here there is none: an issuer's plugin that asks for
//!   any of the three while it draws is refused.
//!
//! WHAT COMES BACK IS UNTRUSTED. An answer that
//! `psibase_client_plugin::coin::held_to` does not pass (a drawing that
//! is not allowed, above all) is refused whole, before anything is kept,
//! and what was kept is held to it again each time it is read from the
//! device. A view shows a drawing ONLY as an image.
//!
//! A COIN THAT IS HALVES. An issuer may answer, in place of a drawing,
//! "half of token A's coin and half of token B's" (a share of a pool of
//! the two). The wallet puts them together, and each half is had UNDER
//! THE SAME RULE AS ANY COIN: A's issuer is asked only if the person
//! accepted a token of it and A is in their list; otherwise that half is
//! the wallet's own plain half. A half whose own coin is halves is not
//! followed. So halves make nobody be asked who would not be asked
//! without them.
//!
//! WHAT IS KEPT. One row a coin ([`KeptCoin`]); one row an account that
//! says which are kept, the oldest first ([`CoinShelf`]), by which at
//! most [`MOST_KEPT`] are kept: past it the oldest is dropped from the
//! device (it stays shown while this plugin runs). One row an app of its
//! kinds ([`KeptKinds`]).

use crate::api;
use crate::api::coins::MOST_KEPT;
use psibase_client_plugin::account_kinds::{self, AccountKind};
use psibase_client_plugin::coin::{self, Coin};
use psibase_client_plugin::names::kept;
use psibase_client_plugin::{self as pcp, table, Batch, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// One side of one token's coin as its issuer's plugin drew it, kept on
/// this device for one account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptCoin {
    /// The NUMBER of the account it was asked for.
    pub user: u64,
    /// The NUMBER of the token's issuer: whose plugin drew it.
    pub issuer: u64,
    pub token: u32,
    /// `coin::FRONT` or `coin::BACK`.
    pub side: u8,
    /// `coin::LIST` or `coin::LARGE`.
    pub detail: u8,
    /// What the issuer's plugin answered, as `coin::held_to` passed it:
    /// a drawing, or the two tokens it is halves of.
    pub coin: Coin,
}
table!(KeptCoin, persistent, (u64, u64, u32, u8, u8), |row| (
    row.user, row.issuer, row.token, row.side, row.detail
));

/// Which coin a kept row is, within its account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CoinPlace {
    pub issuer: u64,
    pub token: u32,
    pub side: u8,
    pub detail: u8,
}

/// The coins kept on this device for one account, the oldest first: what
/// bounds them ([`MOST_KEPT`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CoinShelf {
    /// The NUMBER of the account: the row's key.
    pub user: u64,
    pub coins: Vec<CoinPlace>,
}
table!(CoinShelf, persistent, u64, |row| row.user);

/// What an app calls the kinds of account it keeps for people, as its
/// plugin said and a reader shows (`account_kinds::read`), kept on this
/// device for one account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptKinds {
    /// The NUMBER of the account it was asked for.
    pub user: u64,
    /// The NUMBER of the app.
    pub app: u64,
    pub kinds: Vec<AccountKind>,
}
table!(KeptKinds, persistent, (u64, u64), |row| (row.user, row.app));

/// A token of the person's list, and whether its issuer's plugin may be
/// asked for its coin (the caller's to have decided: the module's head).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Wanted {
    /// The issuer's plugin may be asked. False: the token has no coin
    /// here, and nobody is asked for one.
    pub may: bool,
    pub token: u32,
    /// The NUMBER of the token's issuer.
    pub issuer: u64,
    /// The issuer as an app is addressed: its account's spelling.
    pub app: String,
    /// The token's name within its issuer; empty for none.
    pub name: String,
    /// The token as it is called ("psi", "mybank.usd"): what the wallet's
    /// own plain half is lettered from, where the token is a half.
    pub label: String,
}

/// Whether an account's text is one an app is addressed by: its
/// spelling. (A hashed account whose spelling the host has not is the `#`
/// text of its number, which names no app.)
pub fn addressed(account: &str) -> bool {
    !account.is_empty() && !account.starts_with('#')
}

/// (user, issuer, token, side, detail)
type Key = (u64, u64, u32, u8, u8);

thread_local! {
    /// What this plugin knows of a coin since it started: the document,
    /// or None (none is kept and the issuer was asked, or is being asked,
    /// once). A coin that is not here was not looked for yet.
    static SEEN: RefCell<BTreeMap<Key, Option<Coin>>> = const { RefCell::new(BTreeMap::new()) };
    /// The same for an app's kinds, by (user, app).
    static KINDS: RefCell<BTreeMap<(u64, u64), Vec<AccountKind>>> = const { RefCell::new(BTreeMap::new()) };
}

/// Nothing was looked for yet: a module as new.
pub fn as_new() {
    SEEN.with(|seen| seen.borrow_mut().clear());
    KINDS.with(|kinds| kinds.borrow_mut().clear());
}

fn seen(key: &Key) -> Option<Option<Coin>> {
    SEEN.with(|seen| seen.borrow().get(key).cloned())
}

/// THE COINS OF THESE TOKENS, as far as they are had: at once, from what
/// this plugin holds and what is kept on the device, one for each of
/// `tokens` in that order. The issuer of a token whose coin is had
/// nowhere is asked for it, ONCE, by a task of its own: nothing here
/// waits for it, and the open queries are answered again when it comes
/// (`live::announce_coins`).
///
/// `listed`: the tokens of the person's list, each with whether its
/// issuer may be asked (the caller's to have decided: the module's head).
/// A token whose issuer may not be asked, or that is not listed, has no
/// coin here, whether it was asked for or is the half of another's.
pub async fn shown(
    user: u64,
    listed: &[Wanted],
    tokens: &[u32],
    side: u8,
    detail: u8,
) -> Result<Vec<api::ShownCoin>> {
    let of = |token: u32| listed.iter().find(|want| want.token == token);
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        let mut shown = api::ShownCoin {
            token: *token,
            ..api::ShownCoin::default()
        };
        let had = match of(*token) {
            Some(want) if want.may => had(user, want, side, detail).await?,
            _ => None,
        };
        match had {
            Some(Coin {
                halves: Some(halves),
                ..
            }) => {
                for half in [halves.left, halves.right] {
                    // (A half whose own coin is halves is not followed.)
                    let (label, svg) = match of(half) {
                        Some(want) if want.may => (
                            want.label.clone(),
                            had_drawing(user, want, side, detail).await?,
                        ),
                        Some(want) => (want.label.clone(), String::new()),
                        None => Default::default(),
                    };
                    shown.halves.push(api::CoinHalf {
                        token: half,
                        label,
                        svg,
                    });
                }
            }
            Some(drawn) => shown.svg = drawn.svg,
            None => {}
        }
        out.push(shown);
    }
    Ok(out)
}

/// A token's coin where it is a drawing, as far as it is had; empty
/// otherwise.
async fn had_drawing(user: u64, want: &Wanted, side: u8, detail: u8) -> Result<String> {
    Ok(match had(user, want, side, detail).await? {
        Some(Coin {
            halves: None, svg, ..
        }) => svg,
        _ => String::new(),
    })
}

/// One coin as far as it is had: what this plugin holds of it, else what
/// the device keeps; and where neither has it, its issuer's plugin is
/// asked, once, by a task of its own, and there is none for now.
async fn had(user: u64, want: &Wanted, side: u8, detail: u8) -> Result<Option<Coin>> {
    let key = (user, want.issuer, want.token, side, detail);
    if let Some(known) = seen(&key) {
        return Ok(known);
    }
    // (What the device holds is held to the form again: a row there is
    // the host's to keep, not this plugin's to trust.)
    let kept = Table::<KeptCoin>::new()
        .get(&key)
        .await?
        .map(|row| row.coin)
        .filter(|coin| coin::held_to(coin, want.token, detail).is_ok());
    // (Another query may have looked while the device answered.)
    if let Some(known) = seen(&key) {
        return Ok(known);
    }
    SEEN.with(|seen| seen.borrow_mut().insert(key, kept.clone()));
    if kept.is_none() {
        pcp::spawn(asked(user, want.clone(), side, detail));
    }
    Ok(kept)
}

/// Asks the issuer's plugin for one coin and keeps what it drew. A
/// failure of any kind is "no coin of the issuer's": it stays so while
/// this plugin runs.
async fn asked(user: u64, want: Wanted, side: u8, detail: u8) -> Result<()> {
    let Ok(drawn) = coin::ask(&want.app, want.token, &want.name, side, detail).await else {
        return Ok(());
    };
    // (Nothing is kept for an account that is not the one signed in now.)
    if kept::me() != user {
        return Ok(());
    }
    let place = CoinPlace {
        issuer: want.issuer,
        token: want.token,
        side,
        detail,
    };
    // (A device that cannot keep it still shows it while this plugin runs.)
    let _ = keep(user, &place, &drawn).await;
    SEEN.with(|seen| {
        seen.borrow_mut()
            .insert((user, want.issuer, want.token, side, detail), Some(drawn))
    });
    crate::live::announce_coins();
    Ok(())
}

/// The shelf with `place` put last, and what is past [`MOST_KEPT`] taken
/// from its front: the shelf, and the places given up.
pub fn shelved(mut coins: Vec<CoinPlace>, place: &CoinPlace) -> (Vec<CoinPlace>, Vec<CoinPlace>) {
    coins.retain(|kept| kept != place);
    coins.push(place.clone());
    let over = coins.len().saturating_sub(MOST_KEPT);
    let dropped = coins.drain(..over).collect();
    (coins, dropped)
}

/// Keeps one coin on the device, and gives up the oldest past the bound:
/// all in one write, made only if nobody else wrote the shelf since it
/// was read (another page of the same wallet).
async fn keep(user: u64, place: &CoinPlace, coin: &Coin) -> Result<()> {
    let shelves = Table::<CoinShelf>::new();
    for _ in 0..4 {
        let was = shelves.get(&user).await?;
        let (coins, dropped) = shelved(
            was.as_ref()
                .map(|shelf| shelf.coins.clone())
                .unwrap_or_default(),
            place,
        );
        let mut batch = Batch::new()
            .put_if(&CoinShelf { user, coins }, was.as_ref())
            .put(&KeptCoin {
                user,
                issuer: place.issuer,
                token: place.token,
                side: place.side,
                detail: place.detail,
                coin: coin.clone(),
            });
        for old in &dropped {
            batch = batch.erase::<KeptCoin>(&(user, old.issuer, old.token, old.side, old.detail));
        }
        if batch.commit().await? {
            return Ok(());
        }
    }
    Err(Error::new(
        "the coins kept on this device were changed elsewhere at the same moment",
    ))
}

/// FORGETS THE COINS OF ONE TOKEN, both sides at both sizes: on the
/// device and in this plugin. The open queries are answered again, and
/// the issuer's plugin is asked once more for what they select.
pub async fn redraw(token: u32) -> Result<()> {
    let user = kept::me();
    if user == 0 {
        return Err(crate::errors::ErrorType::NotSignedIn.into());
    }
    let shelves = Table::<CoinShelf>::new();
    let mut written = false;
    for _ in 0..4 {
        let Some(was) = shelves.get(&user).await? else {
            written = true;
            break;
        };
        let (gone, coins): (Vec<CoinPlace>, Vec<CoinPlace>) = was
            .coins
            .iter()
            .cloned()
            .partition(|place| place.token == token);
        if gone.is_empty() {
            written = true;
            break;
        }
        let mut batch = Batch::new().put_if(&CoinShelf { user, coins }, Some(&was));
        for old in &gone {
            batch = batch.erase::<KeptCoin>(&(user, old.issuer, old.token, old.side, old.detail));
        }
        if batch.commit().await? {
            written = true;
            break;
        }
    }
    if !written {
        return Err(Error::new(
            "the coins kept on this device were changed elsewhere at the same moment: try again",
        ));
    }
    SEEN.with(|seen| {
        seen.borrow_mut()
            .retain(|key, _| !(key.0 == user && key.2 == token))
    });
    crate::live::announce_coins();
    Ok(())
}

/// WHAT THE APP `app` CALLS ITS KINDS OF ACCOUNT, as far as it is had: at
/// once, from what this plugin holds and what is kept on the device;
/// empty where it names none or was not heard yet. An app that was never
/// asked for this account is asked ONCE, by a task of its own; the open
/// queries are answered again when it answers (`live::announce_kinds`).
///
/// `spelled`: the app as it is addressed. The caller has decided that it
/// may be asked (the module's head).
pub async fn kinds_of(user: u64, app: u64, spelled: &str) -> Result<Vec<AccountKind>> {
    let key = (user, app);
    if let Some(known) = KINDS.with(|kinds| kinds.borrow().get(&key).cloned()) {
        return Ok(known);
    }
    let kept = Table::<KeptKinds>::new().get(&key).await?;
    if let Some(known) = KINDS.with(|kinds| kinds.borrow().get(&key).cloned()) {
        return Ok(known);
    }
    // (What the device holds is read as a reader reads an answer.)
    let known = kept
        .as_ref()
        .map(|row| account_kinds::read(row.kinds.clone()))
        .unwrap_or_default();
    KINDS.with(|kinds| kinds.borrow_mut().insert(key, known.clone()));
    if kept.is_none() {
        let spelled = spelled.to_string();
        pcp::spawn(async move {
            let Ok(kinds) = account_kinds::ask(&spelled).await else {
                return Ok(());
            };
            if kept::me() != user {
                return Ok(());
            }
            let _ = Table::<KeptKinds>::new()
                .put(&KeptKinds {
                    user,
                    app,
                    kinds: kinds.clone(),
                })
                .await;
            let named = !kinds.is_empty();
            KINDS.with(|held| held.borrow_mut().insert(key, kinds));
            if named {
                crate::live::announce_kinds();
            }
            Ok(())
        });
    }
    Ok(known)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(token: u32) -> CoinPlace {
        CoinPlace {
            issuer: 7,
            token,
            side: coin::FRONT,
            detail: coin::LIST,
        }
    }

    #[test]
    fn a_coin_is_shelved_last_and_the_oldest_past_the_bound_are_given_up() {
        let (coins, dropped) = shelved(vec![place(1), place(2)], &place(3));
        assert_eq!(
            (coins, dropped),
            (vec![place(1), place(2), place(3)], vec![])
        );
        // One that is shelved already moves to the end: it is the newest.
        let (coins, dropped) = shelved(vec![place(1), place(2), place(3)], &place(1));
        assert_eq!(
            (coins, dropped),
            (vec![place(2), place(3), place(1)], vec![])
        );
        // At the bound the oldest gives way.
        let full: Vec<CoinPlace> = (1..=MOST_KEPT as u32).map(place).collect();
        let (coins, dropped) = shelved(full.clone(), &place(9_999));
        assert_eq!(coins.len(), MOST_KEPT);
        assert_eq!(dropped, [place(1)]);
        assert_eq!(coins.last(), Some(&place(9_999)));
        assert_eq!(coins.first(), Some(&place(2)));
        // One that is there already drops nothing.
        let (coins, dropped) = shelved(full, &place(5));
        assert_eq!((coins.len(), dropped), (MOST_KEPT, vec![]));
    }
}
