//! THE PERSON'S OWN LIST OF THEIR TOKENS (gofractally/psibase#2848): a
//! name of their own for a token, the order they put their tokens in,
//! whether the list is grouped by issuer, and which groups are folded.
//!
//! WHERE IT IS KEPT: on this device and nowhere else. One row of a
//! persistent table ([`OwnList`]: kept by the host, under the supervisor's
//! store), by the NUMBER of the person's account. Nothing of it is on
//! chain, nothing of it is sent to anybody, and no other app's plugin is
//! answered any of it (`live::Root::token_list`, `own_names`: the wallet's
//! own view alone). Another device of the same person has its own.
//!
//! AN ACCOUNT IN IT IS A NUMBER (gofractally/psibase#2608): an issuer is
//! kept and compared by its number, whichever text a row or a view has it
//! as (a spelling, or the `#` text of a hashed account's number).
//!
//! A NAME OF THE PERSON'S OWN NEVER STANDS FOR THE TOKEN: the list gives
//! it BESIDE the token's unique name ([`api::ListedToken`]), so that a
//! name a person typed cannot pass for another token.
//!
//! What is here that needs no host ([`arrange`], [`searched`], [`moved`],
//! [`issuer_moved`], [`checked_name`]) is a function of what it is given:
//! the native tests call it as it is.

use crate::api::{self, own_list::*, ApiHandler};
use crate::named::Named;
use crate::plugin::Tokens;
use psibase_client_plugin::names::kept;
use psibase_client_plugin::{self as pcp, table, Error, Page, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::{BTreeMap, BTreeSet};

/// A person's own name for one token.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OwnName {
    pub token: u32,
    pub name: String,
}

/// What one person made of their list of tokens on this device. Kept by
/// the host; one row an account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OwnList {
    /// The NUMBER of the account whose list this is: the row's key.
    pub user: u64,
    /// The person's own names, by the token's number.
    pub names: Vec<OwnName>,
    /// The tokens the person gave a place, in their order. A token that
    /// is not here is listed after these, by its number.
    pub order: Vec<u32>,
    /// The issuers (their numbers) the person gave a place, in their
    /// order: the order of the groups where the list is grouped.
    pub issuers: Vec<u64>,
    /// The list is grouped by issuer.
    pub by_issuer: bool,
    /// The issuers (their numbers) whose groups are folded away.
    pub folded: Vec<u64>,
}
table!(OwnList, persistent, u64, |row| row.user);

/// (It holds no account as text: there is nothing in it to name.)
impl Named for OwnList {
    fn name(&mut self) {}
}

impl OwnList {
    /// The person's own name for `token`; empty: none.
    pub fn name_of(&self, token: u32) -> String {
        self.names
            .iter()
            .find(|own| own.token == token)
            .map_or_else(String::new, |own| own.name.clone())
    }
}

pub const NAME_TOO_LONG: &str = "A name of your own is at most 24 characters.";
pub const NAME_NOT_TEXT: &str = "A name of your own is one line of text.";
pub const NAME_HIDDEN: &str =
    "A name of your own has no character that is not shown: type it again.";
pub const TOO_MANY_NAMES: &str =
    "You have named 500 of the tokens in your list on this device: take a name away first.";
pub const NOT_LISTED: &str = "That token is not in your list.";
pub const NOT_AN_ISSUER: &str = "None of your tokens is issued by that account.";
pub const CHANGED_ELSEWHERE: &str =
    "Your list was changed elsewhere at the same moment: try again.";

// ---------------------------------------------------------------------
// What needs no host

/// A character that is written as nothing, or that turns the text around
/// it: a zero-width space, the marks of a direction (an override, an
/// embedding, an isolate), a soft hyphen, a filler, a tag. A name that
/// held one could look empty, or read backwards.
fn hidden(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// A character that is written only WITH another: the two joiners (an
/// emoji of several, a script that needs one) and the variation
/// selectors (an emoji's form). They pass inside a name; a name made of
/// nothing else is not one.
fn joins(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}' | '\u{FE00}'..='\u{FE0F}')
}

/// A name of a person's own as it is kept: the spaces around it dropped.
/// Empty: no name. Refused: more than [`NAME_MAX`] characters; a
/// character that is not written (a line break, a tab, any control); a
/// character that is not SHOWN or that turns the text around it
/// ([`hidden`]); a name with nothing in it that is shown.
pub fn checked_name(name: &str) -> std::result::Result<String, &'static str> {
    let name = name.trim();
    if name.chars().any(char::is_control) {
        return Err(NAME_NOT_TEXT);
    }
    if name.chars().any(hidden) || (!name.is_empty() && name.chars().all(joins)) {
        return Err(NAME_HIDDEN);
    }
    if name.chars().count() > NAME_MAX {
        return Err(NAME_TOO_LONG);
    }
    Ok(name.to_string())
}

/// `items` in a person's order: those that have a place in `order`, as
/// `order` has them; then the rest, in the order they came in. (So a
/// token or an issuer that is new to the list appears at its end.) The
/// places are looked up in ONE map made of `order` once.
fn in_order<T: Copy + Ord>(mut items: Vec<T>, order: &[T]) -> Vec<T> {
    let mut place: BTreeMap<T, usize> = BTreeMap::new();
    for (at, placed) in order.iter().enumerate() {
        place.entry(*placed).or_insert(at);
    }
    // (Stable: what has no place keeps the order it came in.)
    items.sort_by_key(|item| place.get(item).copied().unwrap_or(usize::MAX));
    items
}

/// `order` with `item` put just before `beside`, or just after it.
/// `listed`: what is listed now, in the person's order.
///
/// THE MOVE IS MADE IN THE WHOLE ORDER: the places kept (of what is
/// listed now and of what is not), then what is listed and has no place
/// yet. So what is NOT listed now stays between the neighbours it had: a
/// token that left the list comes back where it was among them, unless
/// the person moved one of those meanwhile.
///
/// Past [`MOST_PLACES`] the places of what is not listed now are given
/// up, the last first; what is listed keeps its place. None: one of the
/// two is not listed, or they are the same.
fn placed<T: Copy + Ord>(
    listed: &[T],
    order: &[T],
    item: T,
    beside: T,
    after: bool,
) -> Option<Vec<T>> {
    if item == beside || !listed.contains(&item) || !listed.contains(&beside) {
        return None;
    }
    let mut seen: BTreeSet<T> = BTreeSet::from([item]);
    let mut next: Vec<T> = order
        .iter()
        .chain(listed)
        .copied()
        .filter(|x| seen.insert(*x))
        .collect();
    let at = next.iter().position(|x| *x == beside)?;
    next.insert(if after { at + 1 } else { at }, item);
    let mut over = next.len().saturating_sub(MOST_PLACES);
    if over > 0 {
        let here: BTreeSet<T> = listed.iter().copied().collect();
        let mut at = next.len();
        while over > 0 && at > 0 {
            at -= 1;
            if !here.contains(&next[at]) {
                next.remove(at);
                over -= 1;
            }
        }
        next.truncate(MOST_PLACES);
    }
    Some(next)
}

/// The person's order of tokens after `token` was moved to just before
/// `beside` (or just after it). `listed`: the tokens the wallet lists
/// now, in any order. None: the move names a token that is not listed.
pub fn moved(
    listed: &[u32],
    order: &[u32],
    token: u32,
    beside: u32,
    after: bool,
) -> Option<Vec<u32>> {
    let now = in_order(listed.to_vec(), order);
    placed(&now, order, token, beside, after)
}

/// The issuers of `tokens` (each a token's number and its issuer's), in
/// the person's order: an issuer that has no place comes after those
/// that have, where its first token is in the person's order of tokens.
pub fn issuers_in_order(tokens: &[(u32, u64)], own: &OwnList) -> Vec<u64> {
    let ids = in_order(tokens.iter().map(|(id, _)| *id).collect(), &own.order);
    let mut issuers: Vec<u64> = Vec::new();
    for id in ids {
        if let Some((_, issuer)) = tokens.iter().find(|(token, _)| *token == id) {
            if !issuers.contains(issuer) {
                issuers.push(*issuer);
            }
        }
    }
    in_order(issuers, &own.issuers)
}

/// The person's order of issuers after `issuer`'s group moved one place
/// up, or `down`. `tokens`: as for [`issuers_in_order`]. `Some(None)`:
/// it is at the end it would leave, and nothing moves. None: `issuer`
/// issues none of the tokens.
pub fn issuer_moved(
    tokens: &[(u32, u64)],
    own: &OwnList,
    issuer: u64,
    down: bool,
) -> Option<Option<Vec<u64>>> {
    let now = issuers_in_order(tokens, own);
    let at = now.iter().position(|x| *x == issuer)?;
    let beside = if down {
        now.get(at + 1)
    } else {
        at.checked_sub(1).and_then(|before| now.get(before))
    };
    Some(beside.and_then(|beside| placed(&now, &own.issuers, issuer, *beside, down)))
}

/// The number of a token's issuer, as a row holds the account (a
/// spelling, or the `#` text of its number).
///
/// A ROW WHOSE ISSUER DOES NOT READ AS AN ACCOUNT IS NOT LISTED UNDER A
/// GUESS: it fails, saying which token. (The wallet writes that text from
/// a number itself, `state::token_info` and `names::called`: one that
/// does not read back is a fault of the plugin's, and a group of "no
/// issuer" that can be neither folded nor moved would hide it.)
fn issuer_of(token: &api::TokenInfo) -> std::result::Result<u64, String> {
    kept::number_of(&token.issuer)
        .filter(|number| *number != 0)
        .ok_or_else(|| issuer_not_read(token.id, &token.issuer))
}

/// What is said of a token whose issuer does not read as an account.
pub fn issuer_not_read(token: u32, issuer: &str) -> String {
    format!("The issuer of token #{token} cannot be read as an account (\"{issuer}\"): your list is not shown under a guess.")
}

/// A token as the list shows it: the wallet's row of it, under the
/// person's own name, with a line only for what is not zero, and the one
/// number of it ([`api::ListedToken::total`]): what is the person's of
/// it, which is every figure but what they hold for others.
fn listed(row: api::TokenFigures, own: &OwnList) -> api::ListedToken {
    // (A figure is the plugin's own writing of an amount, which
    // `to_units` reads back exactly.)
    let theirs = row
        .figures
        .iter()
        .filter(|figure| figure.id != api::group::HELD_BY_YOU)
        .filter_map(|figure| crate::show::to_units(&figure.figure, row.token.precision))
        .fold(0u64, u64::saturating_add);
    api::ListedToken {
        total: crate::show::short_figure(theirs, row.token.precision, TOTAL_DIGITS),
        own_name: own.name_of(row.token.id),
        token: row.token,
        token_name: row.token_name,
        route: row.route,
        figures: row.figures.into_iter().filter(|f| !f.zero).collect(),
        waiting: row.waiting,
        to_claim: row.to_claim,
        status: row.status,
        names: row.names,
    }
}

/// THE LIST: the wallet's rows of the user's tokens (`rows`, in any
/// order; `more`: the user has more than these) as the person arranged
/// them. It fails where a row's issuer does not read as an account
/// ([`issuer_of`]).
pub fn arrange(
    rows: Vec<api::TokenFigures>,
    more: bool,
    own: &OwnList,
) -> std::result::Result<api::TokenList, String> {
    let searchable = rows.len() > SEARCH_FROM;
    let of: Vec<(u32, u64)> = rows
        .iter()
        .map(|row| Ok((row.token.id, issuer_of(&row.token)?)))
        .collect::<std::result::Result<_, String>>()?;
    let ids = in_order(of.iter().map(|(id, _)| *id).collect(), &own.order);
    let mut rows: Vec<Option<api::TokenFigures>> = rows.into_iter().map(Some).collect();
    // (Each row once, in the person's order.)
    let tokens: Vec<api::ListedToken> = ids
        .iter()
        .filter_map(|id| {
            let at = of.iter().position(|(token, _)| token == id)?;
            rows[at].take().map(|row| listed(row, own))
        })
        .collect();
    let groups = if tokens.is_empty() {
        Vec::new()
    } else if !own.by_issuer {
        vec![api::TokenGroup {
            issuer: String::new(),
            folded: false,
            tokens,
        }]
    } else {
        let mut groups: Vec<(u64, api::TokenGroup)> = issuers_in_order(&of, own)
            .into_iter()
            .map(|issuer| {
                let group = api::TokenGroup {
                    folded: own.folded.contains(&issuer),
                    ..api::TokenGroup::default()
                };
                (issuer, group)
            })
            .collect();
        for token in tokens {
            let issuer = issuer_of(&token.token)?;
            if let Some((_, group)) = groups.iter_mut().find(|(of, _)| *of == issuer) {
                if group.tokens.is_empty() {
                    group.issuer = token.token.issuer.clone();
                }
                group.tokens.push(token);
            }
        }
        groups.into_iter().map(|(_, group)| group).collect()
    };
    Ok(api::TokenList {
        groups,
        by_issuer: own.by_issuer,
        searchable,
        more,
        no_match: String::new(),
        searched: false,
    })
}

/// Whether a token of the list is what a person searched for. `typed`:
/// what they typed, in lower case, with no space around it.
///
/// A token is found by its own name, by its unique name AS IT IS SHOWN
/// (its issuer by the spelling the plugin wrote), and by its issuer AS IT
/// IS TYPED: the account whose name is exactly what was typed, by its
/// NUMBER, so that a hashed issuer the host gave no spelling for (shown
/// as the `#` text of its number) is still found by its name.
fn matches(token: &api::ListedToken, typed: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(typed);
    has(&token.own_name)
        || has(&token.token_name)
        || has(&token.token.label)
        || kept::number_of(typed)
            .is_some_and(|account| account != 0 && issuer_of(&token.token) == Ok(account))
}

/// The list with only what `search` finds. Nothing typed, or a list too
/// short to be searched: the list as it is. A group none of whose tokens
/// is found is left out; none is folded, and the list says that it is
/// what a search found (`searched`: a view offers no fold then); where
/// nothing is found the list says so ([`NO_MATCH`]).
pub fn searched(mut list: api::TokenList, search: &str) -> api::TokenList {
    let typed = search.trim().to_lowercase();
    if typed.is_empty() || !list.searchable {
        return list;
    }
    list.searched = true;
    for group in &mut list.groups {
        group.tokens.retain(|token| matches(token, &typed));
        group.folded = false;
    }
    list.groups.retain(|group| !group.tokens.is_empty());
    if list.groups.is_empty() {
        list.no_match = NO_MATCH.to_string();
    }
    list
}

// ---------------------------------------------------------------------
// The kept row

/// What the person whose account's number is `user` made of their list
/// on this device; nothing (an empty row) for nobody, and for a person
/// who changed nothing. (A live query asks it for the account signed in
/// when it is answered, and keeps what it read under that number:
/// `live::Need::OwnList`.)
pub async fn kept_of(user: u64) -> Result<OwnList> {
    if user == 0 {
        return Ok(OwnList::default());
    }
    Ok(Table::<OwnList>::new()
        .get(&user)
        .await?
        .unwrap_or_else(|| OwnList {
            user,
            ..OwnList::default()
        }))
}

/// Changes the signed-in person's row: `alter` is given the row as it is
/// kept NOW and the row is written only if nobody else wrote it since
/// (another page of the same wallet); the open live queries that select
/// the list are then answered again. A change that changes nothing
/// writes nothing.
async fn change(alter: impl Fn(&mut OwnList) -> Result<()>) -> Result<()> {
    let user = kept::me();
    if user == 0 {
        return Err(crate::errors::ErrorType::NotSignedIn.into());
    }
    let table = Table::<OwnList>::new();
    for _ in 0..4 {
        let was = table.get(&user).await?;
        let mut row = was.clone().unwrap_or_else(|| OwnList {
            user,
            ..OwnList::default()
        });
        alter(&mut row)?;
        if was.as_ref() == Some(&row)
            || (was.is_none()
                && row
                    == OwnList {
                        user,
                        ..OwnList::default()
                    })
        {
            return Ok(());
        }
        if table.put_if(&row, was.as_ref()).await? {
            crate::live::announce_own_list();
            return Ok(());
        }
    }
    Err(Error::new(CHANGED_ELSEWHERE))
}

/// The tokens the wallet lists for the user now, each with its issuer's
/// number.
async fn listed_now() -> Result<Vec<(u32, u64)>> {
    let rows = Tokens
        .figures(None, Page::first(pcp::page::MAX_PAGE))
        .await?;
    rows.nodes()
        .map(|row| Ok((row.token.id, issuer_of(&row.token).map_err(Error::new)?)))
        .collect()
}

/// The issuer a view named, among the issuers of the listed tokens: by
/// its number.
fn issuer_named(issuer: &str, tokens: &[(u32, u64)]) -> Result<u64> {
    kept::number_of(issuer.trim())
        .filter(|number| *number != 0 && tokens.iter().any(|(_, of)| of == number))
        .ok_or_else(|| Error::new(NOT_AN_ISSUER))
}

// ---------------------------------------------------------------------
// The intents (`api::Api`: who may call each is `callers`)

/// `names` with `name` as the person's own name for `token` (empty: the
/// name is taken away). A token is named by its NUMBER alone and nothing
/// is read to name it: a name for a token the person does not hold, or
/// for a number no token has, is kept like any other.
///
/// NAMES ARE NOT TAKEN AWAY WHEN A TOKEN LEAVES THE LIST (it comes back
/// under its name). So that the names of tokens long gone never stand in
/// the way: a new name past [`MOST_NAMES`] takes the place of the OLDEST
/// name of a token that is not in `listed` (the person's list now; None:
/// not read, since it is read only at the bound). Refused
/// ([`TOO_MANY_NAMES`]) only where every kept name is of a listed token:
/// each of those is in the list, to be found and taken away.
pub fn named(
    names: &mut Vec<OwnName>,
    token: u32,
    name: &str,
    listed: Option<&[u32]>,
) -> std::result::Result<(), &'static str> {
    let had = names.iter().position(|own| own.token == token);
    match (had, name.is_empty()) {
        (Some(at), true) => {
            names.remove(at);
        }
        (Some(at), false) => names[at].name = name.to_string(),
        (None, true) => {}
        (None, false) => {
            if names.len() >= MOST_NAMES {
                let gone = listed
                    .and_then(|listed| names.iter().position(|own| !listed.contains(&own.token)))
                    .ok_or(TOO_MANY_NAMES)?;
                names.remove(gone);
            }
            names.push(OwnName {
                token,
                name: name.to_string(),
            });
        }
    }
    Ok(())
}

pub async fn name_token(token: u32, name: String) -> Result<()> {
    let name = checked_name(&name).map_err(Error::new)?;
    // (The list is read only where a name may have to give way: at the
    // bound. A row that reached it between this read and the write is
    // refused, and the person's next try reads the list.)
    let at_most = kept_of(kept::me()).await?.names.len() >= MOST_NAMES;
    let listed: Option<Vec<u32>> = if at_most && !name.is_empty() {
        Some(listed_now().await?.into_iter().map(|(id, _)| id).collect())
    } else {
        None
    };
    change(|row| named(&mut row.names, token, &name, listed.as_deref()).map_err(Error::new)).await
}

pub async fn move_token(token: u32, beside: u32, after: bool) -> Result<()> {
    let listed: Vec<u32> = listed_now().await?.into_iter().map(|(id, _)| id).collect();
    change(|row| {
        row.order = moved(&listed, &row.order, token, beside, after)
            .ok_or_else(|| Error::new(NOT_LISTED))?;
        Ok(())
    })
    .await
}

pub async fn move_issuer(issuer: String, down: bool) -> Result<()> {
    let tokens = listed_now().await?;
    let issuer = issuer_named(&issuer, &tokens)?;
    change(|row| {
        if let Some(next) =
            issuer_moved(&tokens, row, issuer, down).ok_or_else(|| Error::new(NOT_AN_ISSUER))?
        {
            row.issuers = next;
        }
        Ok(())
    })
    .await
}

pub async fn group_by_issuer(on: bool) -> Result<()> {
    change(|row| {
        row.by_issuer = on;
        Ok(())
    })
    .await
}

pub async fn fold_issuer(issuer: String, folded: bool) -> Result<()> {
    let tokens = listed_now().await?;
    let issuer = issuer_named(&issuer, &tokens)?;
    change(|row| {
        row.folded.retain(|x| *x != issuer);
        if folded {
            // (What is past the most kept is dropped from the front: the
            // oldest folds open again.)
            row.folded.push(issuer);
            let over = row.folded.len().saturating_sub(MOST_PLACES);
            row.folded.drain(..over);
        }
        Ok(())
    })
    .await
}
