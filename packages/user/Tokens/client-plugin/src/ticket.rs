//! Forms: what each command asks, in which words, and what is wrong with
//! a draft as it stands. A function of the draft and of what the plugin
//! knows ([`Context`]), with no host: `plugin.rs` gathers the context,
//! and `place` does what a ready form's draft says.

use crate::api::{self, draft as kind, Draft, Field, Form};
use crate::show::{self, Names};

/// What the plugin knows that a form is said from.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The signed-in account; empty for nobody.
    pub user: String,
    /// The draft's token, where one was named and exists.
    pub token: Option<api::TokenInfo>,
    /// The user's balance of it (`None`: no record of it), and what they
    /// do with what they are sent of it.
    pub balance: Option<String>,
    pub state: String,
    /// The tokens the user has some of to send, with what they have.
    pub spendable: Vec<(api::TokenInfo, String)>,
    /// A keeper's terms for the account the draft names (`deposit`,
    /// `withdraw`): read from the chain, or why they could not be.
    pub custody: Option<Result<api::CustodyTerms, String>>,
    /// A symbol's price now (`buy-symbol` without a most to pay).
    pub price: Option<Result<api::Price, String>>,
    /// What is in the account a `move` takes from, where that is not the
    /// balance and the plugin holds it.
    pub from_amount: Option<String>,
    /// What can still be minted of the token (the most that may exist
    /// less what does), where the tables follow the token (`mint`).
    pub mintable: Option<String>,
    /// THE BASIS of `balance`, `from_amount` and `mintable`: the block they are as
    /// of, when the plugin's state is live and at or past its floor
    /// (`state::basis`). `None`: they are only what the plugin has heard
    /// and may be behind. NOTHING IS REFUSED ON THEM THEN, and no sentence
    /// is made of them: the command goes to the chain, whose refusal is
    /// the truth. (A keeper's terms carry their own: `CustodyTerms::block`.)
    pub basis: Option<u32>,
    /// What `accept-all` would accept now ([`claimable`]); `None` for
    /// every other form.
    pub claimable: Option<Claimable>,
}

/// WHAT `accept-all` TAKES, of the transfers the plugin holds: `rows`
/// (token, sender, tag, amount), in the order they are listed, at most
/// [`api::ACCEPT_ALL_MOST`]; `eligible`: how many could be taken were
/// there no bound; `sums`: the total of the taken rows of each token, as
/// it is shown ("12.5000 PSI"), in the order the tokens first appear.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Claimable {
    pub rows: Vec<(u32, String, String, String)>,
    pub eligible: u32,
    pub sums: Vec<String>,
}

/// A transfer that waits, as [`claimable`] reads it.
pub struct Waits<'a> {
    pub token: u32,
    pub creditor: &'a str,
    pub debitor: &'a str,
    pub tag: &'a str,
    pub amount: &'a str,
    pub frozen: bool,
}

/// THE ROWS `accept-all` TAKES. Of `waiting` (in the order the wallet
/// lists it): those sent TO `user`, not frozen, of `token` (0: any), and
/// of a token the user has accepted (`accepted`: the token's details where
/// the user holds its own balance row, `None` otherwise). A first payment
/// of a token is never among them: taking it is agreeing to the issuer's
/// terms, which is done on that token's own screen. A row whose amount
/// cannot be read is left out too.
pub fn claimable<'a>(
    waiting: impl IntoIterator<Item = Waits<'a>>,
    user: &str,
    token: u32,
    accepted: impl Fn(u32) -> Option<api::TokenInfo>,
) -> Claimable {
    let mut out = Claimable::default();
    let mut totals: Vec<(api::TokenInfo, u64)> = Vec::new();
    for w in waiting {
        if w.debitor != user || w.frozen || (token != 0 && w.token != token) {
            continue;
        }
        let Some(info) = accepted(w.token) else {
            continue;
        };
        let Some(units) = show::to_units(w.amount, info.precision) else {
            continue;
        };
        out.eligible += 1;
        if out.rows.len() >= api::ACCEPT_ALL_MOST as usize {
            continue;
        }
        out.rows.push((
            w.token,
            w.creditor.to_string(),
            w.tag.to_string(),
            w.amount.to_string(),
        ));
        match totals.iter_mut().find(|(t, _)| t.id == w.token) {
            Some((_, sum)) => *sum = sum.saturating_add(units),
            None => totals.push((info, units)),
        }
    }
    out.sums = totals
        .iter()
        .map(|(info, units)| {
            show::amount_text(
                &show::from_units(*units, info.precision),
                &show::name_of(info),
            )
        })
        .collect();
    out
}

/// "5 transfers: 12.5000 PSI, 3 FOO"; with more waiting than are taken,
/// "the first 16 of 20 transfers: ...". What the approval, the receipt
/// and the request all say of an `accept-all`.
pub fn claimable_words(c: &Claimable) -> String {
    let taken = c.rows.len();
    let count = if c.eligible as usize > taken {
        format!("the first {taken} of {} transfers", c.eligible)
    } else if taken == 1 {
        "1 transfer".to_string()
    } else {
        format!("{taken} transfers")
    };
    format!("{count}: {}", c.sums.join(", "))
}

pub const SIGN_IN: &str = "Sign in to use your wallet: this is done as your account.";
pub const NO_SUCH_TOKEN: &str = "There is no such token.";
pub const NOT_A_TOKEN: &str = "A token is its symbol or its number.";
pub const NOT_AN_ACCOUNT: &str = "That is not an account name.";
pub const OWN_ACCOUNT: &str = "That is your own account.";
pub const OWN_KEEPER: &str =
    "That is your own account: what you hold for yourself is your balance.";
pub const NOT_A_TYPE: &str =
    "A type is a number from 16 to 255: the ones below are the network's own.";
pub const NOT_DAYS: &str = "Days: a number from 1 to 366.";

/// The words of a kind: title, button, while it runs, done, failed.
fn words(kind_: &str) -> [&'static str; 5] {
    match kind_ {
        kind::SEND => ["Send", "Send", "Sending", "Sent", "Could not send"],
        kind::BURN => [
            "Burn",
            "Burn for good",
            "Burning",
            "Burned",
            "Could not burn",
        ],
        kind::DEPOSIT => [
            "Deposit",
            "Deposit",
            "Depositing",
            "Deposited",
            "Could not deposit",
        ],
        kind::DEPOSIT_FOR => [
            "Deposit for somebody else",
            "Deposit",
            "Depositing",
            "Deposited",
            "Could not deposit",
        ],
        kind::WITHDRAW => [
            "Withdraw",
            "Withdraw",
            "Withdrawing",
            "It is in your balance",
            "Could not withdraw",
        ],
        kind::ACCEPT => [
            "Accept",
            "Accept",
            "Accepting",
            "Accepted",
            "Could not accept",
        ],
        kind::ACCEPT_ALL => [
            "Accept all",
            "Accept all",
            "Accepting",
            "They are in your balance",
            "Could not accept",
        ],
        kind::DECLINE => [
            "Decline",
            "Decline",
            "Declining",
            "Declined; it was sent back",
            "Could not decline",
        ],
        kind::CANCEL => [
            "Take back",
            "Take back",
            "Cancelling",
            "Cancelled; it is back in your balance",
            "Could not cancel",
        ],
        kind::TOKEN_STATE => [
            "What happens to what you are sent",
            "Save",
            "Saving",
            "Saved",
            "Could not save",
        ],
        kind::WATCH => ["Watch a token", "Save", "Saving", "Saved", "Could not save"],
        kind::CREATE => [
            "A new token",
            "Create token",
            "Creating your token",
            "Token created",
            "Could not create the token",
        ],
        kind::MINT => [
            "Mint",
            "Mint",
            "Minting",
            "Minted into your balance",
            "Could not mint",
        ],
        kind::TAKE => [
            "Take from an address",
            "Take",
            "Taking",
            "Taken",
            "Could not take",
        ],
        kind::FREEZE => [
            "Freeze an address",
            "Save",
            "Saving",
            "Saved",
            "Could not save",
        ],
        kind::FLAG => [
            "A token's setting",
            "Save",
            "Saving",
            "Saved",
            "Could not save",
        ],
        kind::ICON => [
            "Icon",
            "Set icon",
            "Uploading the icon",
            "Icon set",
            "Could not set the icon",
        ],
        kind::REMOVE_ICON => [
            "Remove the icon",
            "Remove icon",
            "Removing the icon",
            "Icon removed",
            "Could not remove the icon",
        ],
        kind::ACCEPT_TOKEN => [
            "Accept this token",
            "Accept token",
            "Accepting the token",
            "You accepted the token",
            "Could not accept the token",
        ],
        kind::UNNAME_TOKEN => [
            "Take the symbol off",
            "Take the symbol off",
            "Taking the symbol off",
            "The symbol is off the token; you hold it again",
            "Could not take the symbol off",
        ],
        kind::PRICE => [
            "A symbol's price",
            "Look it up",
            "Looking it up",
            "Looked up",
            "Its price could not be looked up",
        ],
        kind::BUY_SYMBOL => [
            "Buy a symbol",
            "Buy",
            "Buying",
            "The symbol is on the token",
            "Could not buy the symbol",
        ],
        kind::NAME_TOKEN => [
            "Put a symbol you hold on a token",
            "Put the symbol on",
            "Putting the symbol on",
            "The token has its symbol",
            "Could not put the symbol on",
        ],
        kind::NEW_ACCOUNT => [
            "A new sub-account",
            "Create account",
            "Creating the account",
            "Account created",
            "Could not create the account",
        ],
        kind::PUT_IN => [
            "Into the sub-account",
            "Put in",
            "Moving",
            "Moved",
            "Could not move",
        ],
        kind::TAKE_OUT => [
            "Out of the sub-account",
            "Take out",
            "Moving",
            "Moved",
            "Could not move",
        ],
        kind::MOVE => [
            "Move between your accounts",
            "Move",
            "Moving",
            "Moved",
            "Could not move",
        ],
        kind::NAME_ACCOUNT => ["Its name", "Save", "Saving", "Saved", "Could not save"],
        kind::OFFER => [
            "What you offer as a keeper",
            "Save",
            "Saving",
            "Saved",
            "Could not save",
        ],
        kind::ALLOW => [
            "Let an app take payments",
            "Allow",
            "Saving",
            "Allowed",
            "Could not allow",
        ],
        kind::REVOKE | kind::REVOKE_PAYMENT => [
            "Take a permission back",
            "Take back",
            "Saving",
            "Taken back",
            "Could not take it back",
        ],
        kind::BETWEEN => [
            "Withdraw",
            "Withdraw",
            "Withdrawing",
            "It is in your balance",
            "Could not withdraw",
        ],
        kind::ORDER => [
            "A standing order",
            "Save",
            "Saving",
            "Saved",
            "Could not save",
        ],
        _ => ["", "", "", "", ""],
    }
}

/// The address an issuer's form (`take`, `freeze`) is about: the one the
/// draft gives (`from`), or the balance of the account it names.
pub fn issuers_address(draft: &api::Draft) -> api::Address {
    if draft.from.trustee.is_empty() {
        api::Address::own(draft.account.trim().to_string())
    } else {
        draft.from.clone()
    }
}

/// The kinds a form exists for.
pub const KINDS: [&str; 34] = [
    kind::SEND,
    kind::BURN,
    kind::DEPOSIT,
    kind::DEPOSIT_FOR,
    kind::WITHDRAW,
    kind::ACCEPT,
    kind::ACCEPT_ALL,
    kind::DECLINE,
    kind::CANCEL,
    kind::TOKEN_STATE,
    kind::WATCH,
    kind::CREATE,
    kind::MINT,
    kind::TAKE,
    kind::FREEZE,
    kind::FLAG,
    kind::ICON,
    kind::REMOVE_ICON,
    kind::ACCEPT_TOKEN,
    kind::UNNAME_TOKEN,
    kind::PRICE,
    kind::BUY_SYMBOL,
    kind::NAME_TOKEN,
    kind::NEW_ACCOUNT,
    kind::PUT_IN,
    kind::TAKE_OUT,
    kind::MOVE,
    kind::NAME_ACCOUNT,
    kind::OFFER,
    kind::ALLOW,
    kind::REVOKE,
    kind::REVOKE_PAYMENT,
    kind::BETWEEN,
    kind::ORDER,
];

/// The token a draft names, as text to look up: its number where a row
/// gave it, else what was typed. A draft that names none names NONE: no
/// form has a token of its own to fall back on.
pub fn token_asked(draft: &Draft) -> String {
    if draft.token != 0 {
        return draft.token.to_string();
    }
    draft.token_text.trim().to_string()
}

/// The token a form is of: the one the draft names; or, for a `send` that
/// names none, the ONE token the user has some of, if it is exactly one
/// (as the page chooses, ui/src/pages/send.tsx). With none or several
/// held, nothing is chosen: the user says which.
pub fn token_chosen(draft: &Draft, spendable: &[(api::TokenInfo, String)]) -> String {
    let asked = token_asked(draft);
    match spendable {
        [(only, _)] if asked.is_empty() && draft.kind == kind::SEND => only.id.to_string(),
        _ => asked,
    }
}

/// How a person writes a token in a field: its symbol, or else its
/// issuer's name of it ("alice.GOLD"; "alice.#7" for one not named).
fn written(token: &api::TokenInfo) -> String {
    if !token.symbol.is_empty() {
        token.symbol.clone()
    } else if !token.issuer_name.is_empty() {
        token.issuer_name.clone()
    } else {
        token.id.to_string()
    }
}

/// The forms that spend from the user's balance.
fn spends(kind_: &str) -> bool {
    matches!(
        kind_,
        kind::SEND
            | kind::BURN
            | kind::DEPOSIT
            | kind::DEPOSIT_FOR
            | kind::NEW_ACCOUNT
            | kind::PUT_IN
    )
}

/// A keeper's type as typed: 16 to 255.
pub fn keeper_type(text: &str) -> Option<u8> {
    let text = text.trim();
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse::<u8>().ok())
        .flatten()
        .filter(|k| *k >= api::link::FIRST_KEEPER_KIND)
}

pub fn days_typed(text: &str) -> Option<u32> {
    let text = text.trim();
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse::<u32>().ok())
        .flatten()
        .filter(|d| (1..=api::link::MAX_DAYS).contains(d))
}

/// "y", "yes", "keep": kept when empty.
pub fn keep_typed(text: &str) -> bool {
    matches!(text.trim(), "y" | "yes" | "keep")
}

/// A file's type by its name, for an icon.
pub fn icon_type(path: &str) -> Option<&'static str> {
    match path.trim().to_ascii_lowercase().rsplit('.').next() {
        Some("png") => Some("image/png"),
        Some("jpg") | Some("jpeg") => Some("image/jpeg"),
        Some("webp") => Some("image/webp"),
        _ => None,
    }
}

/// What a keeper's terms mean for a deposit, said before one is made.
pub fn keeps(terms: &api::CustodyTerms, keeper: &str) -> String {
    if !terms.withdrawable {
        format!("Once it is there, only {keeper} can move it. You cannot take it back yourself.")
    } else {
        format!(
            "It stays yours while {keeper} holds it, and {keeper} can move it as its own rules say. What it still holds you can take back here, {}.",
            if terms.whole_only { "all at once" } else { "in part or in full" }
        )
    }
}

/// What a symbol costs, in words.
pub fn price_words(price: &api::Price) -> String {
    let name = price.symbol.to_uppercase();
    if price.taken {
        format!("{name} is taken")
    } else if !price.for_sale {
        format!(
            "symbols of {} letters are not for sale now",
            price.symbol.len()
        )
    } else {
        format!(
            "{name} costs {} {} now",
            show::grouped(&price.price),
            price.token
        )
    }
}

struct Build<'a> {
    draft: &'a Draft,
    ctx: &'a Context,
    fields: Vec<Field>,
    /// A required field is empty.
    missing: bool,
    names: Names,
}

impl<'a> Build<'a> {
    fn token_name(&self) -> String {
        self.ctx
            .token
            .as_ref()
            .map(show::name_of)
            .unwrap_or_default()
    }

    fn push(
        &mut self,
        name: &str,
        label: &str,
        optional: bool,
        problem: Option<String>,
    ) -> &mut Field {
        let value = match (name, &self.ctx.token) {
            // A token a row gave is shown by its number.
            ("token", _) if self.draft.token != 0 && self.draft.token_text.is_empty() => {
                self.draft.token.to_string()
            }
            // The one token the user holds, chosen for a send that named none.
            ("token", Some(token))
                if self.draft.token_text.trim().is_empty() && self.draft.kind == kind::SEND =>
            {
                written(token)
            }
            _ => self.draft.get(name).to_string(),
        };
        if value.trim().is_empty() && !optional {
            self.missing = true;
        }
        self.fields.push(Field {
            name: name.to_string(),
            label: label.to_string(),
            value,
            problem: problem.unwrap_or_default(),
            optional,
            fixed: self.draft.is_fixed(name).then_some(true),
            ..Field::default()
        });
        self.fields.last_mut().unwrap()
    }

    /// The token: as typed, and whether there is one.
    fn token(&mut self) {
        let asked = token_asked(self.draft);
        let problem = if asked.is_empty() {
            None
        } else if !show::is_token_name(&asked) {
            Some(NOT_A_TOKEN.to_string())
        } else if self.ctx.token.is_none() {
            Some(NO_SUCH_TOKEN.to_string())
        } else {
            None
        };
        let spends = spends(&self.draft.kind);
        // A token the user has NONE of cannot be spent: said once, here
        // (and not again as "You have 0.0000" under the amount), with the
        // block it is as of; without a basis it is not said at all. In a
        // send the user chooses another; what a link fixed they cannot.
        let problem = problem.or_else(|| {
            let (name, block) = (self.token_name(), self.ctx.basis?);
            (spends && self.has_none()).then(|| {
                let choose = if self.draft.kind == kind::SEND && !self.draft.is_fixed("token") {
                    " Choose a token you hold."
                } else {
                    ""
                };
                format!("You have no {name} as of block {block}.{choose}")
            })
        });
        let choices = self
            .ctx
            .spendable
            .iter()
            .map(|(token, amount)| api::Choice {
                value: written(token),
                label: format!("{} · {}", show::name_of(token), show::grouped(amount)),
            })
            .collect();
        let field = self.push("token", "Token", false, problem);
        field.placeholder = "Symbol or number".to_string();
        if spends {
            field.choices = choices;
        }
    }

    /// The form's token is one the user has none of (as far as is held).
    fn has_none(&self) -> bool {
        self.ctx.token.is_some() && self.ctx.balance.as_deref().is_some_and(show::is_zero)
    }

    /// An amount of the draft's token. `most`: what there is to take it
    /// from, and the sentence that says so when it is over.
    fn amount_of(
        &mut self,
        name: &str,
        label: &str,
        most: Option<(&str, String)>,
    ) -> Option<String> {
        let typed = self.draft.get(name).trim().to_string();
        let precision = self.ctx.token.as_ref().map(|t| t.precision);
        let mut normal = None;
        let problem = match (typed.is_empty(), precision) {
            (true, _) | (_, None) => None,
            (false, Some(places)) => match show::to_units(&typed, places) {
                // What a link asked for is not the user's to type again:
                // said of the request (the page's words), not as a hint.
                None if self.draft.is_fixed(name) => Some(format!(
                    "{} has {places} decimal places, and {} asked has more.",
                    self.token_name(),
                    if name == "amount" {
                        "the amount"
                    } else {
                        "an amount"
                    }
                )),
                None => Some(show::not_an_amount(&typed, Some(places))),
                Some(0) => Some(show::MORE_THAN_ZERO.to_string()),
                Some(units) => {
                    normal = Some(show::from_units(units, places));
                    match &most {
                        Some((most, over))
                            if show::to_units(most, places).is_some_and(|m| units > m) =>
                        {
                            Some(over.clone())
                        }
                        _ => None,
                    }
                }
            },
        };
        let (unit, placeholder) = (
            self.token_name(),
            precision.map(show::example_amount).unwrap_or_default(),
        );
        let failed = problem.is_some();
        let field = self.push(name, label, false, problem);
        field.unit = unit;
        field.placeholder = placeholder;
        normal.filter(|_| !failed)
    }

    /// An amount spent from the user's balance: over it is refused only
    /// on a balance with its basis, which the sentence says. Of a token
    /// the user has none of, the token's field says so, once.
    fn spend(&mut self) -> Option<String> {
        let (asked, name) = (self.draft.is_fixed("amount"), self.token_name());
        let most = self
            .ctx
            .balance
            .clone()
            .zip(self.ctx.basis)
            .filter(|(have, _)| !show::is_zero(have))
            .map(|(have, block)| {
                let over = if asked {
                    format!(
                        "You have {} {name} as of block {block}, which is less than it asks.",
                        show::grouped(&have)
                    )
                } else {
                    format!("You have {} as of block {block}.", show::grouped(&have))
                };
                (have, over)
            });
        let most = most
            .as_ref()
            .map(|(have, over)| (have.as_str(), over.clone()));
        self.amount_of("amount", "Amount", most)
    }

    fn account(&mut self, name: &str, label: &str, own: Option<&str>) {
        let typed = self.draft.get(name).trim().to_string();
        let problem = if typed.is_empty() {
            None
        } else if let (true, Some((who, network))) =
            (self.draft.kind == kind::SEND, show::elsewhere(&typed))
        {
            // (Not "not an account": an account of another network,
            // which is the bridge's to send to.)
            Some(show::on_another_network(&who, &network))
        } else if !show::is_account(&typed) {
            Some(NOT_AN_ACCOUNT.to_string())
        } else if own.is_some() && typed == self.ctx.user {
            own.map(str::to_string)
        } else {
            None
        };
        self.push(name, label, false, problem).placeholder = "Account name".to_string();
    }

    fn memo(&mut self) {
        let problem = show::memo_problem(&self.draft.memo);
        self.push("memo", "Memo (optional)", true, problem);
    }

    fn keeper_type(&mut self) {
        let typed = self.draft.type_text.trim();
        let problem =
            (!typed.is_empty() && keeper_type(typed).is_none()).then(|| NOT_A_TYPE.to_string());
        self.push("type", "Type", false, problem).placeholder = "16".to_string();
    }

    fn sub_name(&mut self, name: &str, label: &str, optional: bool) {
        let typed = self.draft.get(name);
        let problem = if typed.is_empty() || typed == "-" {
            None
        } else {
            api::name_refusal(typed).map(|why| format!("A sub-account's name: {why}."))
        };
        self.push(name, label, optional, problem);
    }

    fn plain(&mut self, name: &str, label: &str, problem: Option<String>) -> &mut Field {
        self.push(name, label, false, problem)
    }
}

/// What a command asks, and what is wrong with the draft as it is.
pub fn form(draft: &Draft, ctx: &Context) -> Form {
    let [title, action, doing, done, failed] = words(&draft.kind);
    let mut form = Form {
        kind: draft.kind.clone(),
        title: title.to_string(),
        action: action.to_string(),
        doing: doing.to_string(),
        done: done.to_string(),
        failed: failed.to_string(),
        draft: draft.clone(),
        ..Form::default()
    };
    if title.is_empty() {
        form.problem = format!("There is no form called {:?}.", draft.kind);
        return form;
    }
    if ctx.user.is_empty() && draft.kind != kind::PRICE {
        form.problem = SIGN_IN.to_string();
        return form;
    }
    let mut b = Build {
        draft,
        ctx,
        fields: Vec::new(),
        missing: false,
        names: Names::default(),
    };
    let token_name = b.token_name();
    // What a link asked for: its members are fixed, and the form says
    // the request's own words (`asks`, `decline`).
    let asked = draft.fixed.is_some();
    let mut needs_token = true;
    match draft.kind.as_str() {
        kind::SEND => {
            b.account(
                "account",
                "To",
                Some(if asked {
                    "It asks you to pay yourself."
                } else {
                    OWN_ACCOUNT
                }),
            );
            if let Some(amount) = b.spend() {
                form.draft.amount = amount;
            }
            b.token();
            b.memo();
            form.note =
                "They may need to accept it. Until they do, you can take it back.".to_string();
            if asked {
                // An invoice: the page's words (ui/src/pages/invoice.tsx).
                let to = b.names.at(draft.account.trim());
                // (The amount as the token writes it; one it cannot write, as asked.)
                let pay = match &ctx.token {
                    Some(token) if !draft.amount.trim().is_empty() => {
                        let amount = show::normalize(&draft.amount, token.precision)
                            .unwrap_or_else(|| draft.amount.trim().to_string());
                        format!("Pay {}", show::amount_text(&amount, &token_name))
                    }
                    _ => "Pay".to_string(),
                };
                form.title = "Payment request".to_string();
                form.asks = Some(format!(
                    "{to} asks you to pay. Nothing is sent until you press Pay."
                ));
                (form.action, form.doing, form.done, form.failed) = (
                    pay,
                    "Paying".to_string(),
                    "Paid".to_string(),
                    "Could not pay".to_string(),
                );
                form.decline = Some("Decline".to_string());
            }
        }
        kind::BURN => {
            if let Some(amount) = b.spend() {
                form.draft.amount = amount;
            }
            b.token();
            b.memo();
            form.note = "Burned tokens are gone for good.".to_string();
        }
        kind::MINT => {
            // Over what can still be minted: refused with its basis only.
            let most = ctx.mintable.clone().zip(ctx.basis).map(|(most, block)| {
                (
                    most.clone(),
                    format!("The most is {} as of block {block}.", show::grouped(&most)),
                )
            });
            let most = most
                .as_ref()
                .map(|(most, over)| (most.as_str(), over.clone()));
            if let Some(amount) = b.amount_of("amount", "Amount", most) {
                form.draft.amount = amount;
            }
            b.token();
            b.memo();
            form.note = "New tokens go to your balance.".to_string();
        }
        kind::TAKE => {
            if let Some(amount) = b.amount_of("amount", "Amount", None) {
                form.draft.amount = amount;
            }
            b.token();
            if draft.from.trustee.is_empty() {
                b.account("account", "From account", None);
            }
            b.memo();
            // (Whether what is taken is destroyed or kept is said by
            // whoever opens the form: `option`, `destroy` unless `keep`.)
            if !matches!(draft.option.trim(), "" | "destroy" | "keep") {
                form.problem = "What is taken is destroyed, or kept: destroy or keep.".to_string();
            }
            form.note = match draft.option.trim() {
                "keep" => "The issuer's right: takes tokens out of an address of this token into your own balance.".to_string(),
                _ => "The issuer's right: takes tokens out of an address of this token and destroys them.".to_string(),
            };
        }
        kind::FREEZE => {
            b.token();
            if draft.from.trustee.is_empty() {
                b.account("account", "Account", None);
            }
            // (`option`: `on` freezes, `off` unfreezes; said by whoever
            // opens the form.)
            form.note = match draft.option.trim() {
                "off" => "Unfrozen, the address takes and gives again.".to_string(),
                "on" => "Frozen, an address takes nothing in and lets nothing out, for everybody but the token's issuer.".to_string(),
                _ => {
                    form.problem = "An address is frozen or unfrozen: on or off.".to_string();
                    String::new()
                }
            };
        }
        kind::DEPOSIT | kind::DEPOSIT_FOR | kind::WITHDRAW => {
            let deposit = draft.kind != kind::WITHDRAW;
            let keeper = draft.account.trim().to_string();
            let terms = ctx.custody.as_ref().and_then(|c| c.as_ref().ok());
            // The keeper's account was read for this form, and the read
            // says its block: what it holds and its terms refuse only
            // with that basis (0: the host gave no stamp; then nothing is
            // refused on them), and not below the plugin's own basis.
            let read_at = terms
                .map(|t| t.block)
                .filter(|b| *b > 0 && ctx.basis.is_none_or(|basis| *b >= basis));
            let k = if keeper.is_empty() {
                String::new()
            } else {
                b.names.at(&keeper)
            };
            // The amount is checked against where it comes from: the
            // balance, or what the keeper holds; what leaves only all at
            // once is taken back whole.
            let amount = if deposit {
                b.spend()
            } else {
                // (Where it holds none, the form says so, once.)
                let most = terms
                    .zip(read_at)
                    .filter(|(t, _)| !show::is_zero(&t.held))
                    .map(|(t, block)| {
                        (
                            t.held.clone(),
                            format!(
                                "{k} holds {} for you as of block {block}.",
                                show::grouped(&t.held)
                            ),
                        )
                    });
                let most = most
                    .as_ref()
                    .map(|(held, over)| (held.as_str(), over.clone()));
                b.amount_of("amount", "Amount", most)
            };
            if let Some(amount) = amount {
                form.draft.amount = amount;
            }
            b.token();
            b.account(
                "account",
                if deposit { "With" } else { "From" },
                Some(OWN_KEEPER),
            );
            if draft.kind == kind::DEPOSIT_FOR {
                b.account("beneficiary", "For", None);
            }
            b.keeper_type();
            if deposit {
                b.memo();
            } else {
                let problem = (!draft.tag.is_empty()
                    && crate::logic::tag_value(&draft.tag).is_none())
                .then(|| "Not an escrow's tag.".to_string());
                b.push("tag", "Tag", true, problem);
            }
            form.note = match (deposit, terms) {
                (true, Some(terms)) if terms.takes_deposits => keeps(terms, &k),
                (true, _) => "With: the account that will keep it for you. Type: the number of its kind of account.".to_string(),
                (false, _) => "From: the account that keeps it for you. It comes back into your balance.".to_string(),
            };
            // Why nothing can be done here at all, in the order a person
            // would check; said only once the keeper's account is read.
            if draft.kind != kind::DEPOSIT_FOR {
                match &ctx.custody {
                    Some(Err(why)) => {
                        form.problem = format!("What {k} holds for you could not be read: {why}")
                    }
                    Some(Ok(terms)) if deposit => {
                        // (A token the user has none of: the token's field says so.)
                        if let (false, Some(block)) = (terms.takes_deposits, read_at) {
                            form.problem = format!("{k} has not opened this holding to deposits of {token_name} as of block {block}.");
                        } else if !(b.has_none() && ctx.basis.is_some()) {
                            form.caution = format!("Read the name before you deposit: {k}. Anyone can make an account with a name close to one you know.");
                        }
                    }
                    Some(Ok(terms)) => {
                        if let (true, Some(block)) = (show::is_zero(&terms.held), read_at) {
                            form.problem = format!(
                                "{k} holds no {token_name} for you there as of block {block}."
                            );
                        } else if let (false, Some(block)) = (terms.withdrawable, read_at) {
                            form.problem = format!("As of block {block}, only {k} can move what it holds for you there. You cannot take it back yourself.");
                        } else if terms.whole_only && !show::is_zero(&terms.held) {
                            // All of it or nothing: the amount is not the user's to choose.
                            form.draft.amount = terms.held.clone();
                            if let Some(field) = b.fields.iter_mut().find(|f| f.name == "amount") {
                                field.value = terms.held.clone();
                                field.problem.clear();
                            }
                            form.note =
                                format!("What {k} holds for you there leaves only all at once.");
                        }
                    }
                    None => {}
                }
            }
            if asked && !keeper.is_empty() {
                // A keeper's link: the page's words (ui/src/pages/custody.tsx).
                form.asks = Some(if deposit {
                    format!("Move some of your balance into what {k} holds for you. Check who will hold it and how much: nothing moves until you press Deposit.")
                } else {
                    format!("Take back into your balance what {k} holds for you. Nothing moves until you press Withdraw.")
                });
                form.decline = Some("Cancel".to_string());
            }
        }
        kind::ACCEPT | kind::DECLINE | kind::CANCEL => {
            // A row's own: nothing is asked. What is offered beside it,
            // only where the view asked for it.
            if draft.account.is_empty() || draft.tag.is_empty() {
                form.problem = "This is done from the row of a transfer that waits.".to_string();
            }
            // From a row of a token's groups (`option` says which): the
            // row's own words, what it does in a sentence, and what the
            // user says with it (kept in both accounts' history).
            let other = if draft.account.is_empty() {
                String::new()
            } else {
                b.names.at(draft.account.trim())
            };
            let amount = if draft.amount.is_empty() || token_name.is_empty() {
                String::new()
            } else {
                format!(" {}", show::amount_text(&draft.amount, &token_name))
            };
            let said: Option<([&str; 4], String, String)> = match (draft.kind.as_str(), draft.option.as_str()) {
                (kind::ACCEPT, api::claim::CLAIM) => Some((
                    ["Claim", "Claiming", "It is in your balance", "Could not claim"],
                    format!("Claim{amount}"),
                    format!("{other} holds it for you until you claim it. What you say here is kept with the claim, beside what {other} said."),
                )),
                (kind::ACCEPT, api::claim::TERMS) => {
                    let issuer = ctx.token.as_ref().map(|t| b.names.at(&t.issuer)).unwrap_or_default();
                    Some((
                        ["Accept token and claim", "Accepting the token and claiming", "It is in your balance", "Could not claim"],
                        format!("Accept {token_name} and claim{}", amount.trim_end_matches(&format!(" {token_name}"))),
                        format!(
                            "You have not accepted {token_name}. This accepts the token, which is agreeing to the terms of its issuer, {issuer}, and claims what {other} holds for you, in one transaction: both happen or neither. What you say here is kept with the claim."
                        ),
                    ))
                }
                (kind::DECLINE, api::claim::SEND_BACK) => Some((
                    ["Send back", "Sending it back", "Sent back", "Could not send it back"],
                    format!("Send{amount} back"),
                    format!("It goes back into {other}'s balance, with what you say here."),
                )),
                (kind::CANCEL, api::between::TAKE_BACK) => Some((
                    ["Take back", "Taking it back", "It is back in your balance", "Could not take it back"],
                    format!("Take back{amount}"),
                    format!("{other} has not claimed it: until they do you hold it, and can take it back into your balance."),
                )),
                _ => None,
            };
            if let Some(([action, doing, done, failed], title, note)) = said {
                (form.action, form.doing, form.done, form.failed) = (
                    action.to_string(),
                    doing.to_string(),
                    done.to_string(),
                    failed.to_string(),
                );
                form.title = title;
                form.note = note;
                b.memo();
            }
            if draft.kind == kind::ACCEPT
                && draft.from_now_on
                && ctx.state == api::state::ASK
                && !token_name.is_empty()
            {
                form.offers.push(api::RowAction {
                    label: format!("Always accept {token_name}"),
                    primary: false,
                    form: false,
                    draft: Draft {
                        token: draft.token,
                        option: api::state::ACCEPT.to_string(),
                        from_now_on: true,
                        ..Draft::of(kind::TOKEN_STATE)
                    },
                });
            }
        }
        kind::ACCEPT_ALL => {
            // Nothing is asked: the form IS the approval, and says what
            // goes into the balance. (`token` 0: of every token.)
            needs_token = draft.token != 0;
            match ctx.claimable.as_ref().filter(|c| !c.rows.is_empty()) {
                None => {
                    form.problem =
                        "Nothing that waits for you can be accepted here now.".to_string();
                }
                Some(c) => {
                    form.title = format!("Accept {}", claimable_words(c));
                    form.note = "Each goes into your balance, in one transaction: all of them or none. A payment of a token you have not accepted yet is not among them: it is accepted with the token's terms, on that token's own screen.".to_string();
                    if c.eligible as usize > c.rows.len() {
                        form.caution = format!(
                            "{} more stay listed: one transaction takes {} at most. Accept again for the next.",
                            c.eligible as usize - c.rows.len(),
                            api::ACCEPT_ALL_MOST
                        );
                    }
                }
            }
        }
        kind::TOKEN_STATE => {
            b.token();
            let known = matches!(
                draft.option.as_str(),
                api::state::ASK | api::state::ACCEPT | api::state::REJECT
            );
            if !known {
                form.problem = "A token's state is ask, accept or reject.".to_string();
            } else if !token_name.is_empty() {
                form.note = format!(
                    "{} Accepting a token is agreeing to its terms, so this is chosen for each token by itself.",
                    show::arrival_sentence(&draft.option, &token_name)
                );
            }
        }
        kind::WATCH => {
            b.token();
            if !matches!(draft.option.as_str(), "on" | "off") {
                form.problem = "Watching is on or off.".to_string();
            }
            form.note = "Shows a token though you hold none of it.".to_string();
        }
        kind::CREATE => {
            needs_token = false;
            // What the issuer calls it: there from the start, for good.
            let typed = draft.name.trim();
            let problem = (!typed.is_empty() && show::issuer_token_name(typed).is_none())
                .then(|| show::NOT_A_TOKEN_NAME.to_string());
            if let Some(name) = show::issuer_token_name(typed) {
                form.draft.name = name;
            }
            b.plain("name", "Name", problem).placeholder = "GOLD".to_string();
            let decimals = draft.option.trim();
            let places = decimals
                .parse::<u8>()
                .ok()
                .filter(|p| *p <= 8 && decimals.bytes().all(|x| x.is_ascii_digit()));
            let problem = (!decimals.is_empty() && places.is_none())
                .then(|| "Decimals: a number from 0 to 8.".to_string());
            b.plain("option", "Decimals", problem).placeholder = "4".to_string();
            let most = draft.second.trim();
            let problem = match (most.is_empty(), places) {
                (true, _) | (_, None) => None,
                (false, Some(places)) => match show::to_units(most, places) {
                    None => Some(show::not_an_amount(most, Some(places))),
                    Some(0) => Some(show::MORE_THAN_ZERO.to_string()),
                    Some(units) => {
                        form.draft.second = show::from_units(units, places);
                        None
                    }
                },
            };
            let example = places.map(show::example_amount).unwrap_or_default();
            b.plain("second", "At most", problem).placeholder = example;
            form.note = "Name: what you call your token, up to 6 letters and digits. At most: how many can ever exist. Neither can be changed later.".to_string();
        }
        kind::FLAG => {
            b.token();
            let problem = (!draft.option.is_empty() && !matches!(
                    draft.option.as_str(),
                    api::flag::UNRECALLABLE | api::flag::UNFREEZABLE | api::flag::APPROVES_HOLDERS | api::flag::OPEN_TO_ALL
                ))
                .then(|| "The settings are unrecallable, unfreezable, uncancellable, approves-holders and open-to-all.".to_string());
            b.plain("option", "Setting", problem);
            let problem = (!draft.second.is_empty()
                && !matches!(draft.second.as_str(), "on" | "off"))
            .then(|| "on or off.".to_string());
            b.plain("second", "On or off", problem);
            if draft.second == "on" {
                form.caution = match draft.option.as_str() {
                    api::flag::UNFREEZABLE => "Give up freezing? Once set, you can never freeze an address of this token again.".to_string(),
                    api::flag::APPROVES_HOLDERS => "Choose who may hold this token? Once set, an account accepts it only if you approved it. You can turn this off again.".to_string(),
                    api::flag::OPEN_TO_ALL => "Open this token to all? Once set, anyone may accept it and you can never choose who holds it. This cannot be undone.".to_string(),
                    _ => "Give up taking this token back? Once set, it can never be taken from its holders.".to_string(),
                };
            }
        }
        kind::ICON => {
            b.token();
            let path = draft.second.trim();
            let problem = match (path.is_empty(), icon_type(path)) {
                (true, _) => None,
                (false, None) => Some("An icon is a .png, .jpg or .webp file.".to_string()),
                (false, Some(mime)) => {
                    form.draft.option = mime.to_string();
                    None
                }
            };
            b.plain("second", "File", problem);
            form.note = "A .png, .jpg or .webp file, at most 32 KiB.".to_string();
        }
        kind::REMOVE_ICON | kind::ACCEPT_TOKEN | kind::UNNAME_TOKEN => b.token(),
        kind::PRICE => {
            needs_token = false;
            b.plain("option", "Symbol", None).placeholder = "3 to 7 letters".to_string();
        }
        kind::BUY_SYMBOL => {
            b.plain("option", "Symbol", None).placeholder = "3 to 7 letters".to_string();
            b.token();
            // (The most to pay is not asked: the price is shown, to confirm.)
            let most = draft.second.trim().to_string();
            form.note = "3 to 7 letters. The price is shown before anything is bought.".to_string();
            // The price first: what is confirmed is the most to pay.
            if most.is_empty() && !draft.option.trim().is_empty() {
                match &ctx.price {
                    Some(Ok(price)) if price.for_sale => {
                        let name = price.symbol.to_uppercase();
                        let costs = format!("{} {}", show::grouped(&price.price), price.token);
                        form.title = format!("Buy the symbol {name}");
                        form.confirm = vec![
                            format!("{name} costs {costs} now."),
                            "The price moves with demand: you pay the price of the moment,"
                                .to_string(),
                            format!("and never more than {costs}."),
                            format!("It is put on {token_name}."),
                            String::new(),
                            "One transaction: the payment and the purchase, or neither."
                                .to_string(),
                        ];
                        form.draft.second = price.price.clone();
                    }
                    Some(Ok(price)) => form.problem = price_words(price),
                    Some(Err(why)) => {
                        form.problem = format!("Its price could not be looked up: {why}")
                    }
                    None => {}
                }
            }
        }
        kind::NAME_TOKEN => {
            b.token();
            b.plain("option", "Symbol", None);
            form.note = "A symbol of yours that is on no token.".to_string();
        }
        kind::NEW_ACCOUNT => {
            b.sub_name("name", "Name", false);
            b.token();
            if let Some(amount) = b.spend() {
                form.draft.amount = amount;
            }
            b.push("option", "Keep", true, None).placeholder = "y or n".to_string();
            form.note = "Name: up to 16 bytes, kept on the chain as written. Amount: what to put in it now. Keep: y stays at 0 when emptied; n: gone when empty.".to_string();
        }
        kind::PUT_IN | kind::TAKE_OUT => {
            b.sub_name("name", "Name", false);
            b.token();
            let amount = if draft.kind == kind::PUT_IN {
                b.spend()
            } else {
                b.amount_of("amount", "Amount", None)
            };
            if let Some(amount) = amount {
                form.draft.amount = amount;
            }
            form.note = if draft.kind == kind::PUT_IN {
                "From your balance."
            } else {
                "Back to your balance."
            }
            .to_string();
        }
        kind::MOVE => {
            let rows = !draft.from.trustee.is_empty() || !draft.to.trustee.is_empty();
            let most = if rows {
                // From rows: both ends are given; only the amount is asked.
                let place = |address: &api::Address, b: &Build| {
                    if address.is_own() {
                        "your balance".to_string()
                    } else if address.trustee == ctx.user {
                        match api::name_of_tag(&address.tag) {
                            Some(name) => format!("your account \"{name}\""),
                            None => format!("your account with the tag {}", address.tag),
                        }
                    } else {
                        format!("what {} keeps for you", b.names.at(&address.trustee))
                    }
                };
                let (from, to) = (place(&draft.from, &b), place(&draft.to, &b));
                form.note = format!("From {from} to {to}.");
                if draft.from == draft.to {
                    form.problem = "From an account to itself is no movement.".to_string();
                } else if draft.from.beneficiary != ctx.user || draft.to.beneficiary != ctx.user {
                    form.problem =
                        "Both accounts must be yours: to pay somebody, send.".to_string();
                }
                if draft.from.is_own() {
                    ctx.balance.clone()
                } else {
                    ctx.from_amount.clone()
                }
            } else {
                b.sub_name("name", "From", true);
                b.sub_name("other", "To", true);
                if draft.name == draft.other {
                    form.problem = "From an account to itself is no movement.".to_string();
                }
                form.note =
                    "Both are yours, of the same token. An empty name is your balance.".to_string();
                if draft.name.is_empty() || draft.name == "-" {
                    ctx.balance.clone()
                } else {
                    ctx.from_amount.clone()
                }
            };
            b.token();
            let most = most.zip(ctx.basis).map(|(have, block)| {
                (
                    have.clone(),
                    format!(
                        "There is {} there as of block {block}.",
                        show::grouped(&have)
                    ),
                )
            });
            let most = most
                .as_ref()
                .map(|(have, over)| (have.as_str(), over.clone()));
            if let Some(amount) = b.amount_of("amount", "Amount", most) {
                form.draft.amount = amount;
            }
        }
        kind::NAME_ACCOUNT => {
            b.sub_name("name", "Name", false);
            b.token();
            form.note = "Made by an older wallet, which kept names on the device: say the name it was given.".to_string();
        }
        kind::OFFER => {
            b.token();
            b.keeper_type();
            let typed = draft.option.trim();
            let problem = (!typed.is_empty() && !matches!(typed, "none" | "-") && typed.parse::<u8>().is_err())
                .then(|| "Terms: a number (1 the keeper may withdraw, 2 the owner may withdraw, 4 anyone may deposit, 32 kept when empty, 64 all or nothing), or none.".to_string());
            b.plain("option", "Terms", problem);
        }
        kind::ALLOW => {
            b.account(
                "account",
                "App",
                Some(if asked {
                    "It asks for payments to your own account."
                } else {
                    OWN_ACCOUNT
                }),
            );
            b.token();
            if let Some(each) = b.amount_of("each", "Each", None) {
                form.draft.each = each;
            }
            if let Some(total) = b.amount_of("total", "Total", None) {
                form.draft.total = total;
            }
            let problem = (!draft.days.trim().is_empty() && days_typed(&draft.days).is_none())
                .then(|| NOT_DAYS.to_string());
            b.plain("days", "Days", problem);
            form.note = "Each: the most one payment may be. Total: the most in any Days days. Kept on this device; you take it back in Permissions.".to_string();
            if asked {
                // A permission request: the page's words
                // (ui/src/pages/permission-request.tsx).
                let app = b.names.at(draft.account.trim());
                form.title = "Payments without asking".to_string();
                form.asks = Some(format!("{app} asks to take payments from your balance without asking you each time. Nothing is allowed until you press Allow."));
                form.decline = Some("Decline".to_string());
                let units = |text: &str| {
                    ctx.token
                        .as_ref()
                        .and_then(|t| show::to_units(text, t.precision))
                };
                if let (Some(each), Some(total)) = (units(&draft.each), units(&draft.total)) {
                    if total < each {
                        form.problem = "It asks for less in all than for one payment.".to_string();
                    }
                }
            }
        }
        kind::REVOKE | kind::REVOKE_PAYMENT => {
            b.account("account", "App", None);
            b.token();
        }
        kind::BETWEEN => {
            // A row's own: both ends are the row's, and one of them is the
            // user's balance. What is asked is how much, and a memo.
            let me = ctx.user.as_str();
            let (from, to, which) = (&draft.from, &draft.to, draft.option.as_str());
            let party = |a: &api::Address| !a.is_own() && (a.trustee == me || a.beneficiary == me);
            let mine = |a: &api::Address| a.is_own() && a.trustee == me;
            let deposit = matches!(which, api::between::DEPOSIT | api::between::FUEL);
            let known =
                deposit || matches!(which, api::between::WITHDRAW | api::between::TAKE_BACK);
            let ends = if deposit {
                mine(from) && party(to)
            } else {
                party(from) && mine(to)
            };
            if !known || !ends {
                form.problem = "This is done from a row of a token's balances.".to_string();
            }
            let place = |a: &api::Address, b: &Build| {
                if a.trustee == me {
                    format!(
                        "what you hold for {}",
                        if a.beneficiary == me {
                            "yourself".to_string()
                        } else {
                            b.names.at(&a.beneficiary)
                        }
                    )
                } else {
                    format!("what {} holds for you", b.names.at(&a.trustee))
                }
            };
            let [action, doing, done, failed, note] = match which {
                api::between::FUEL => [
                    "Add fuel".to_string(),
                    "Adding fuel".to_string(),
                    "Fuel added".to_string(),
                    "Could not add fuel".to_string(),
                    format!(
                        "From your balance into what {} holds for this account. It is spent on this account's transactions and does not come back into the balance.",
                        b.names.at(&to.trustee)
                    ),
                ],
                api::between::DEPOSIT => [
                    "Deposit".to_string(),
                    "Depositing".to_string(),
                    "Deposited".to_string(),
                    "Could not deposit".to_string(),
                    format!("From your balance into {}.", place(to, &b)),
                ],
                api::between::TAKE_BACK => [
                    "Take back".to_string(),
                    "Taking it back".to_string(),
                    "It is in your balance".to_string(),
                    "Could not take it back".to_string(),
                    format!("Into your balance, out of {}.", place(from, &b)),
                ],
                _ => [
                    "Withdraw".to_string(),
                    "Withdrawing".to_string(),
                    "It is in your balance".to_string(),
                    "Could not withdraw".to_string(),
                    format!("Into your balance, out of {}.", place(from, &b)),
                ],
            };
            form.title = match which {
                api::between::DEPOSIT => "Deposit more".to_string(),
                _ => action.clone(),
            };
            (form.action, form.doing, form.done, form.failed) = (action, doing, done, failed);
            form.note = note;
            let whole = draft.is_fixed("amount");
            let amount = if deposit {
                b.spend()
            } else {
                // What the row held when it was read: the most there is to take.
                let most = (!draft.second.trim().is_empty()).then(|| {
                    (
                        draft.second.trim().to_string(),
                        format!("There is {} there.", show::grouped(draft.second.trim())),
                    )
                });
                let most = most
                    .as_ref()
                    .map(|(have, over)| (have.as_str(), over.clone()));
                b.amount_of("amount", "Amount", most)
            };
            if let Some(amount) = amount {
                form.draft.amount = amount;
            }
            if whole {
                form.note = format!("{} It leaves only all at once.", form.note);
            }
            b.memo();
        }
        kind::ORDER => {
            if draft.from.trustee.is_empty() || !matches!(draft.option.trim(), "on" | "off") {
                form.problem = "This is done from a row of a token's balances.".to_string();
            }
            form.note = "While your standing order is placed, every transfer out of this address emits an event that can be proven to another chain. It moves nothing.".to_string();
        }
        _ => {}
    }
    // The token, where the kind has one: found, or the form cannot be done.
    if needs_token {
        match &ctx.token {
            Some(token) => {
                form.draft.token = token.id;
                if form.draft.token_text.trim().is_empty() {
                    form.draft.token_text = token.id.to_string();
                }
            }
            None => {
                if !b.fields.iter().any(|f| f.name == "token") {
                    // A row's kind: the token is the row's, and it is gone.
                    form.problem = NO_SUCH_TOKEN.to_string();
                } else if token_asked(draft).is_empty() {
                    b.missing = true;
                }
            }
        }
    }
    let Build {
        fields,
        missing,
        names,
        ..
    } = b;
    form.ready = form.problem.is_empty()
        && !missing
        && fields.iter().all(|f| f.problem.is_empty())
        && (!needs_token || ctx.token.is_some());
    form.fields = fields;
    form.names = names.list();
    form
}

/// Why a draft cannot be placed, in one sentence; `None`: it can.
pub fn refusal(form: &Form) -> Option<String> {
    if !form.problem.is_empty() {
        return Some(form.problem.clone());
    }
    if let Some(field) = form.fields.iter().find(|f| !f.problem.is_empty()) {
        return Some(format!("{}: {}", field.label, field.problem));
    }
    if let Some(field) = form.fields.iter().find(|f| {
        !f.optional
            && f.value.trim().is_empty()
            && !(f.name == "amount" && !form.draft.amount.is_empty())
    }) {
        return Some(format!("{} is missing.", field.label));
    }
    (!form.ready).then(|| NO_SUCH_TOKEN.to_string())
}
