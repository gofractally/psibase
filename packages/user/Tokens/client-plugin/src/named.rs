//! THE ACCOUNTS OF A LIVE ANSWER, BY THEIR NAMES (gofractally/psibase#2608).
//!
//! A live query's answer goes to its view as bytes: nobody after the
//! plugin can put a spelling where a record holds an account as the text
//! of its number (`#...` for a hashed account). So every value a live
//! query is answered from is named HERE, once, before it is held
//! (`live::evaluate`): each member that is an account is written as
//! [`write`] writes it.
//!
//! ONE TABLE SAYS WHICH MEMBERS ARE ACCOUNTS: [`named!`] below. An entry
//! lists, for one record of the live schema, its members that are
//! `accounts`, those `inside` which there are records of this table, and
//! those that are `text` (anything else a person reads: an amount, a
//! label, a sentence, a memo, a key). From the one entry come both the
//! code that names the record ([`Named`]) and its line of [`TABLE`].
//!
//! NOTHING IS LEFT OUT SILENTLY:
//! - a value is held by a live query only through `live::kept`, which
//!   takes a [`Named`]: a new record without an entry does not compile,
//!   and neither does an entry whose `inside` member is of a record
//!   without one;
//! - `tests/named.rs` walks the schema the plugin publishes and holds
//!   every type of it to [`TABLE`]: every member that is text in the
//!   schema is listed as an account or as text, every member that is a
//!   record is listed as `inside`, and nothing is listed that the schema
//!   has not. A member added to a record of the schema fails that test
//!   until somebody has said here which of the three it is.

use crate::api;
use crate::names;
use psibase_client_plugin::names::kept;

/// THE NAME WRITTEN FOR AN ACCOUNT IN A LIVE ANSWER, from the text a
/// record holds it as: `kept::written_held`. A spelling is itself; the
/// user's own account is the answer's `user`; any other hashed account is
/// its spelling where the host gave one, else the `#` text of its number,
/// noted as wanted (the live read asks for all that were wanted together
/// and names the same values again: `live::evaluate`). An account the
/// host has no spelling for stays its `#` text.
pub fn write(account: &str) -> String {
    kept::written_held(account)
}

/// A value a live query is answered from: its accounts can be written by
/// their names.
pub trait Named {
    /// Writes every account in it as [`write`] writes it. Naming twice is
    /// naming once: a spelling is left as it is.
    fn name(&mut self);
}

/// One record of the live schema: which of its members are what.
pub struct Entry {
    /// The record's name in the schema.
    pub record: &'static str,
    /// The members that are accounts (as the record's Rust members are
    /// named: the schema has them in camel case).
    pub accounts: &'static [&'static str],
    /// The members that are records of this table (one, a list of them,
    /// or one that may be missing).
    pub inside: &'static [&'static str],
    /// The members that are text and no account.
    pub text: &'static [&'static str],
}

/// The table: an entry for each record, the code that names it and its
/// line of [`TABLE`]. `before`: what is done to the record before its
/// accounts are written.
macro_rules! named {
    ($($record:ident $(before $before:path)? {
        accounts: [$($account:ident),* $(,)?],
        inside: [$($inside:ident),* $(,)?],
        text: [$($text:ident),* $(,)?] $(,)?
    })*) => {
        $(impl Named for api::$record {
            fn name(&mut self) {
                $($before(self);)?
                $(self.$account = write(&self.$account);)*
                $(self.$inside.name();)*
                // (A member listed as text is a member of the record.)
                $(let _ = &self.$text;)*
            }
        })*

        /// Every record of the live schema, with which of its members are
        /// accounts.
        pub const TABLE: &[Entry] = &[$(Entry {
            record: stringify!($record),
            accounts: &[$(stringify!($account)),*],
            inside: &[$(stringify!($inside)),*],
            text: &[$(stringify!($text)),*],
        }),*];
    };
}

/// A token is CALLED by its issuer's spelling (`names::called`): its
/// label is worded from the issuer's number before the issuer is written.
fn called(info: &mut api::TokenInfo) {
    *info = names::called(std::mem::take(info));
}

named! {
    Liveness {
        accounts: [],
        inside: [],
        text: [state, label, title, text, heard],
    }
    BalanceLine {
        accounts: [],
        inside: [token],
        text: [amount, held_for_me, held_for_others, state],
    }
    TokenInfo before called {
        accounts: [issuer],
        inside: [],
        text: [name, label, issued, retired, max_issued],
    }
    OneBalance {
        accounts: [],
        inside: [],
        text: [text, waiting_text],
    }
    PendingTransfer {
        accounts: [creditor, debitor],
        inside: [],
        // (`token`: the token's label.)
        text: [token, amount, memo],
    }
    Held {
        accounts: [custodian],
        inside: [],
        text: [token, amount],
    }
    TokenFigures {
        accounts: [],
        inside: [token, figures],
        // (`names`: the accounts written `@name` in the record's
        // sentences, which the plugin words with them: `plugin::figures`.)
        text: [token_name, route, to_claim, status, names],
    }
    // (The person's own list. `own_name` is a name the PERSON typed for
    // a token: it is no account, and is never read for one.)
    TokenList {
        accounts: [],
        inside: [groups],
        text: [no_match],
    }
    TokenGroup {
        accounts: [issuer],
        inside: [tokens],
        text: [],
    }
    ListedToken {
        // (`names`: as in `TokenFigures`.)
        accounts: [],
        inside: [token, figures],
        // (`display_name`, `description`: what its issuer says of it.
        // Text beside the name, never an account and never read for
        // one.)
        text: [token_name, own_name, display_name, description, route, to_claim, status, names],
    }
    // (A coin: `svg` is a drawing, shown as an image and never read.)
    // (`rim`: its issuer's words, text and never an account.)
    ShownCoin {
        accounts: [],
        inside: [halves],
        text: [svg, rim, back_svg],
    }
    // (`name`: the half's token as it is called, which `live` takes from
    // the token's details AS THEY WERE WRITTEN: its issuer is spelled
    // there already.)
    CoinHalf {
        accounts: [],
        inside: [],
        text: [name, svg],
    }
    // (What an issuer says of its token: text, never an account.)
    TokenWords {
        accounts: [],
        inside: [],
        text: [display_name, description],
    }
    Figure {
        accounts: [],
        inside: [],
        text: [id, label, figure],
    }
    Groups {
        accounts: [],
        inside: [token, balance, yours, held_for_you, held_by_you],
        // (`names`: as in `TokenFigures`; worded with the sentences by
        // `plugin::groups`.)
        text: [token_name, title, to_claim, notes, more, names],
    }
    Group {
        accounts: [],
        inside: [rows],
        text: [id, heading, role, party_heading, name_heading, amount_heading, total, total_note, empty],
    }
    GroupRow {
        accounts: [party],
        inside: [address, marks, actions, more],
        // (`key` is the row's key among a token's rows, made of its
        // accounts' numbers: it names the row, and is not read. `name` is
        // what the address is for. `names`: as in `TokenFigures`.)
        text: [key, what, name, memo, amount, figure, note, detail, names],
    }
    Address {
        accounts: [trustee, beneficiary],
        inside: [],
        // (`name`: a sub-account's name.)
        text: [name],
    }
    Mark {
        accounts: [],
        inside: [],
        text: [text, tone],
    }
    RowAction {
        accounts: [],
        inside: [draft],
        text: [label],
    }
    Draft {
        // (What a row gave a form: the other account, and who will own a
        // deposit. A person reads them in the form's fields.)
        accounts: [account, beneficiary],
        inside: [from, to],
        // (`name` and `other`: sub-accounts' names, or a token's.)
        text: [kind, token_text, amount, memo, name, other, type_text, tag, each, total, days, option, second, fixed],
    }
    TokenStats {
        accounts: [],
        inside: [],
        text: [transfers, volume, custody_moves, custody_volume, issued, retired],
    }
    Acceptance {
        accounts: [],
        inside: [token],
        text: [standing],
    }
    AddressState {
        accounts: [],
        inside: [],
        text: [amount],
    }
    CustodyTerms {
        accounts: [],
        inside: [],
        text: [held],
    }
    StandingPermission {
        accounts: [app],
        inside: [payments, to],
        text: [token, each, total, taken, left],
    }
    StandingPayment {
        accounts: [],
        inside: [],
        text: [amount, memo],
    }
    BalanceReader {
        accounts: [app],
        inside: [],
        text: [],
    }
    Activity {
        accounts: [from_holder, from_owner, to_holder, to_owner, by],
        inside: [],
        text: [kind, token, effect, amount, memo, time, sent_memo],
    }
    Requested {
        accounts: [asker, sender, user],
        inside: [from, to, standing],
        text: [id, what, amount, units, memo, state, back],
    }
    Limits {
        accounts: [],
        inside: [],
        text: [each, total],
    }
    HeldBy {
        accounts: [],
        inside: [rows],
        text: [],
    }
    HeldByRow {
        accounts: [],
        inside: [],
        text: [amount],
    }
    AcceptanceOf {
        accounts: [],
        inside: [],
        text: [state],
    }
}

// The shapes a record is held in.

impl<T: Named> Named for Vec<T> {
    fn name(&mut self) {
        self.iter_mut().for_each(Named::name);
    }
}

impl<T: Named> Named for Option<T> {
    fn name(&mut self) {
        if let Some(value) = self {
            value.name();
        }
    }
}

/// A page of a list: its rows. (A cursor is no account.)
impl<T: Named, C> Named for psio::graphql::Connection<T, C> {
    fn name(&mut self) {
        self.edges.iter_mut().for_each(|edge| edge.node.name());
    }
}

/// Rows, and whether there are more.
impl<T: Named> Named for (T, bool) {
    fn name(&mut self) {
        self.0.name();
    }
}
