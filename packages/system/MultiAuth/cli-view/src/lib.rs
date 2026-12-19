//! Shared accounts on a terminal: auth-multi's `/cli/cli.wasm`.
//!
//! The accounts the signed-in person shares (the registry's rows whose auth
//! service is this one, which the app's plugin reads), and for each its open proposals in three groups, as
//! on the page: waiting for you, ready to send, waiting for others. Every
//! line is of the chain as of the last read (`r` reads again).
//!
//! WHAT IS SENT FROM HERE, each the person's own signed transaction, asked
//! for by a key they pressed on the selected proposal: an approval (`a`);
//! where that approval is the last the proposal needs, the approval AND the
//! send in one transaction (the screen says so under the proposal, before
//! the key is pressed); and the send of a proposal that has its approvals
//! (`s`). Whoever sends pays for it: the screen says that too. WHO MAY
//! SEND IS WHO MAY PROPOSE (the service's rule): `s` and its line are for
//! an account the person proposes or approves in, by the level the screen
//! already shows; where the person may only look, nothing is sent.
//!
//! WORDS: shared account, people, proposal, approve. The plumbing's own are
//! behind `d`, Details, as on the page.
//!
//! ACCOUNTS ARE SAID BY NAME (gofractally/psibase#2718 item 8). The
//! plugin's reads say an account as the service does, the text of its
//! number, which for a name that does not fit the number is `#` and 13
//! characters. After each read of the screen the view has the plugin name
//! those (`names`): all of the screen in ONE asking ([`unnamed`],
//! [`name`]), and none where there is none. What is whose is told by
//! number ([`same`]), named or not.

use auth_multi_client_api::{self as api, Approved, Proposal, Record, Shared};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

/// One shared account as the screen shows it.
#[derive(Debug, Clone)]
pub struct Account {
    pub name: String,
    /// `view`, `propose` or `approve`: what the person may do.
    pub level: String,
    /// The role it is reached through; empty: the person's own.
    pub via: String,
    /// None: not shown to this person.
    pub record: Option<Record>,
    /// Its open proposals; an error: the service's sentence.
    pub open: std::result::Result<Vec<Proposal>, String>,
}

/// Everything the screen shows.
#[derive(Default)]
pub struct Model {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// The shared accounts; None: not read yet.
    pub accounts: Option<Vec<Account>>,
    /// Why the chain could not be read: the host's own sentence.
    pub failed: Option<String>,
    /// Which proposal is selected, counted over all that are shown.
    pub selected: usize,
    /// What the last key did, or why it did nothing.
    pub said: Option<String>,
    pub details: bool,
}

pub const HINT: &str =
    "Up/Down: select   a: approve   s: send   r: read again   d: details   Esc: leave";

/// What the screen says under a proposal the person's approval would complete.
pub const LAST_APPROVAL: &str =
    "          Your approval is the last it needs: a approves it and sends it. Sending uses your fuel.";
/// What it says under the proposals that are ready.
pub const SEND_HINT: &str = "          s sends the one selected. Sending uses your fuel.";

fn count(n: u64, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// Which group a proposal is in for this person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    ForYou,
    Ready,
    ForOthers,
}

/// Whether one more approval is all the proposal needs, as the screen
/// shows it (`n of m approvals`).
pub fn last_approval(p: &Proposal) -> bool {
    p.approvals + 1 >= p.approvals_needed
}

/// Whether two texts are of ONE ACCOUNT: by number. The host says who is
/// signed in by name; the service says an account whose name does not fit
/// its number as the text of the number (`#...`). Text that is no
/// account's is nobody's.
pub fn same(one: &str, other: &str) -> bool {
    match (
        pcp::AccountNumber::from_text(one),
        pcp::AccountNumber::from_text(other),
    ) {
        (Some(a), Some(b)) => a.value == b.value,
        _ => false,
    }
}

/// Every account the screen says of one shared account: its own, the role
/// it is reached through, and of each open proposal who proposed it and the
/// service and the sender of each action.
fn said_of(account: &mut Account) -> Vec<&mut String> {
    let mut out = vec![&mut account.name, &mut account.via];
    for p in account.open.iter_mut().flatten() {
        out.push(&mut p.proposer);
        for action in &mut p.actions {
            out.push(&mut action.service);
            out.push(&mut action.sender);
        }
    }
    out
}

/// THE ACCOUNTS OF THE SCREEN THAT ARE HELD AS THE TEXT OF A NUMBER WHICH
/// GIVES NO NAME (`#...`): each once, in the order the screen says them.
/// These, and only these, are asked of the plugin, together.
pub fn unnamed(accounts: &mut [Account]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in accounts.iter_mut().flat_map(said_of) {
        let is_one = pcp::AccountNumber::from_text(text)
            .is_some_and(|number| number.is_hashed() && number.text() == *text);
        if is_one && !out.contains(text) {
            out.push(text.clone());
        }
    }
    out
}

/// Writes `names` (the plugin's answer for `texts`, in order) wherever the
/// screen says one of `texts`. An account the plugin has no name for is
/// answered as it came, and stays.
pub fn name(accounts: &mut [Account], texts: &[String], names: &[String]) {
    for text in accounts.iter_mut().flat_map(said_of) {
        if let Some(at) = texts.iter().position(|known| known == text) {
            text.clone_from(&names[at]);
        }
    }
}

pub fn group(p: &Proposal, user: &str) -> Group {
    if p.complete {
        Group::Ready
    } else if p.can_still_approve.iter().any(|m| same(m, user)) {
        Group::ForYou
    } else {
        Group::ForOthers
    }
}

/// The proposals of the screen in the order they are shown: the order the
/// selection counts in.
pub fn shown(m: &Model) -> Vec<&Proposal> {
    let mut out = Vec::new();
    for account in m.accounts.iter().flatten() {
        let Ok(open) = &account.open else { continue };
        for which in [Group::ForYou, Group::Ready, Group::ForOthers] {
            out.extend(open.iter().filter(|p| group(p, &m.user) == which));
        }
    }
    out
}

/// What a proposal would send, in a line. (A method whose number gives no
/// name is not said here: `api::plain_line`. Details says the number.)
pub fn what(p: &Proposal) -> String {
    match p.actions.as_slice() {
        [] => "nothing".to_string(),
        [one] => api::plain_line(&one.service, &one.method),
        [first, rest @ ..] => format!(
            "{} and {} more",
            api::plain_line(&first.service, &first.method),
            rest.len()
        ),
    }
}

/// Whether somebody at `level` in an account may send what it has
/// approved: the service's rule, who may propose.
pub fn may_send(level: &str) -> bool {
    matches!(level, "propose" | "approve")
}

/// The account `name` as the screen holds it, found by its number (the
/// screen's row and a proposal may each say it by name or as the text of
/// its number); none: it is not on the screen.
fn account_on<'a>(m: &'a Model, name: &str) -> Option<&'a Account> {
    m.accounts.iter().flatten().find(|a| same(&a.name, name))
}

fn level_words(level: &str) -> &'static str {
    match level {
        "approve" => "you approve and propose",
        "propose" => "you propose",
        "view" => "you may look",
        _ => "not yours",
    }
}

fn proposal_lines(p: &Proposal, user: &str, selected: bool, details: bool) -> Vec<String> {
    let by = if same(&p.proposer, user) {
        "you".to_string()
    } else {
        p.proposer.clone()
    };
    let mut out = vec![format!(
        "  {} {:>4}  {}   proposed by {by}   {} of {} approvals",
        if selected { ">" } else { " " },
        p.id,
        what(p),
        p.approvals,
        p.approvals_needed
    )];
    if !p.reason.is_empty() {
        out.push(format!("          \"{}\"", p.reason));
    }
    // (Said with the proposal itself, not behind Details: it is read before an approval.)
    for caution in &p.cautions {
        out.push(format!("        ! {caution}"));
    }
    if details {
        for a in &p.actions {
            out.push(format!(
                "          action {}::{} sent by {}, {} of arguments",
                a.service,
                a.method,
                a.sender,
                count(a.data.len() as u64, "byte")
            ));
        }
        out.push(format!(
            "          proposed {}   open until {}{}",
            p.proposed,
            p.expires,
            if p.control {
                "   changes who controls the account"
            } else {
                ""
            }
        ));
    }
    out
}

/// One shared account, as lines. `at` counts the proposals shown before it.
pub fn account_lines(a: &Account, m: &Model, at: &mut usize) -> Vec<String> {
    let rule = match &a.record {
        Some(r) => format!(
            "{} of its {} must approve",
            r.approvals_needed,
            count(r.approvers as u64, "approver")
        ),
        None => "its rule is not shown to you".to_string(),
    };
    let mut out = vec![format!(
        "{}   {}{}; {rule}",
        a.name,
        level_words(&a.level),
        if a.via.is_empty() {
            String::new()
        } else {
            format!(" (through {})", a.via)
        }
    )];
    if a.record.as_ref().is_some_and(|r| r.public) {
        out.push(format!("  Public. {}", api::PUBLIC_MEANS));
    }
    let open = match &a.open {
        Ok(open) => open,
        Err(why) => {
            // Not "nothing waits": it was not read.
            out.push(format!("! Its proposals could not be read: {why}"));
            return out;
        }
    };
    if open.is_empty() {
        out.push("  Nothing is waiting.".to_string());
    }
    for (which, title) in [
        (Group::ForYou, "  Waiting for you"),
        (Group::Ready, "  Ready to send"),
        (Group::ForOthers, "  Waiting for others"),
    ] {
        let of: Vec<&Proposal> = open.iter().filter(|p| group(p, &m.user) == which).collect();
        if of.is_empty() {
            continue;
        }
        out.push(title.to_string());
        for p in of {
            out.extend(proposal_lines(p, &m.user, *at == m.selected, m.details));
            // (Said before the key is pressed: what `a` does here is more than an approval.)
            if which == Group::ForYou && last_approval(p) {
                out.push(LAST_APPROVAL.to_string());
            }
            *at += 1;
        }
        // (Only where `s` would send: who may only look is shown what is ready and no key for it.)
        if which == Group::Ready && may_send(&a.level) {
            out.push(SEND_HINT.to_string());
        }
    }
    if m.details {
        if let Some(r) = &a.record {
            out.push(format!(
                "  Governed by auth service {}; {} to change who controls it; a proposal stays open {} seconds",
                api::SERVICE,
                r.control_needed,
                r.lifetime
            ));
        }
    }
    out
}

/// The screen as lines: all of what is shown, for the drawing and for tests.
pub fn lines(m: &Model) -> Vec<String> {
    let mut out = vec![match m.user.is_empty() {
        true => "Shared accounts".to_string(),
        false => format!("Shared accounts: {}", m.user),
    }];
    out.push(String::new());
    if m.user.is_empty() {
        out.push(
            "  Nobody is signed in in this terminal. Sign in, and this shows the accounts you share."
                .to_string(),
        );
        return out;
    }
    if let Some(why) = &m.failed {
        // Not "no shared accounts": the chain was not read.
        out.push(format!("! Your shared accounts could not be read: {why}"));
        return out;
    }
    let Some(accounts) = &m.accounts else {
        out.push("  Reading your shared accounts…".to_string());
        return out;
    };
    if accounts.is_empty() {
        out.push("  You share no account.".to_string());
        return out;
    }
    let mut at = 0;
    for account in accounts {
        out.extend(account_lines(account, m, &mut at));
        out.push(String::new());
    }
    if let Some(said) = &m.said {
        out.push(format!("! {said}"));
        out.push(String::new());
    }
    out.push("  Live data from this network.".to_string());
    out
}

/// The proposal `a` would approve and whether it sends it too (the
/// approval is the last it needs), or why there is nothing to approve.
pub fn to_approve(m: &Model) -> std::result::Result<(u64, bool), String> {
    let all = shown(m);
    let Some(p) = all.get(m.selected) else {
        return Err("There is no proposal to approve.".to_string());
    };
    match group(p, &m.user) {
        Group::ForYou => Ok((p.id, last_approval(p))),
        Group::Ready => Err(format!(
            "Proposal {} has the approvals it needs: s sends it.",
            p.id
        )),
        Group::ForOthers if p.approved.iter().any(|a| same(&a.member, &m.user)) => {
            Err(format!("You have approved proposal {} already.", p.id))
        }
        Group::ForOthers => Err(format!("Proposal {} is not yours to approve.", p.id)),
    }
}

/// The proposal `s` would send, or why there is nothing to send.
pub fn to_send(m: &Model) -> std::result::Result<u64, String> {
    let all = shown(m);
    let Some(p) = all.get(m.selected) else {
        return Err("There is no proposal to send.".to_string());
    };
    // (The person's level in the proposal's own account; none: the account is not on the screen.)
    let account = account_on(m, &p.account);
    match group(p, &m.user) {
        Group::Ready if account.is_some_and(|a| may_send(&a.level)) => Ok(p.id),
        // (Nothing is sent for the chain to refuse, and the person to pay for.)
        Group::Ready => Err(match account {
            // (The account as its row on the screen names it.)
            Some(a) if a.level == "view" => format!(
                "Proposal {} is not yours to send: you can view {} but not act for it.",
                p.id, a.name
            ),
            _ => format!("Proposal {} is not yours to send.", p.id),
        }),
        _ => Err(format!(
            "Proposal {} does not have the approvals it needs yet: {} of {}.",
            p.id, p.approvals, p.approvals_needed
        )),
    }
}

/// What is said after `a` on a proposal the approval was to complete.
pub fn approved_words(id: u64, became: &Approved) -> String {
    if became.sent {
        format!("You approved proposal {id}, and it was sent.")
    } else if became.complete {
        // (The approval counted; the send did not go, and says why. It waits under "Ready to send".)
        format!(
            "You approved proposal {id}. Not sent: {}. Select it and press s to send it.",
            became.not_sent.trim_end_matches('.')
        )
    } else {
        format!("You approved proposal {id}. It still needs others.")
    }
}

struct State {
    screen: Option<Screen>,
    model: Model,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { screen: None, model: Model::default() });
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

fn redraw() {
    with(|s| {
        let Some(mut screen) = s.screen.take() else {
            return;
        };
        let text: Vec<Line> = lines(&s.model)
            .into_iter()
            .enumerate()
            .map(|(i, line)| match i {
                0 => Line::styled(
                    line,
                    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ),
                _ if line.starts_with('!') => Line::styled(line, Style::new().fg(Color::Yellow)),
                _ if line.starts_with("  >") => {
                    Line::styled(line, Style::new().add_modifier(Modifier::REVERSED))
                }
                _ if !line.starts_with(' ') && !line.is_empty() => {
                    Line::styled(line, Style::new().add_modifier(Modifier::BOLD))
                }
                _ => Line::from(line),
            })
            .collect();
        screen.draw(|frame| {
            frame.render_widget(
                Paragraph::new(text).wrap(Wrap { trim: false }),
                frame.area(),
            )
        });
        s.screen = Some(screen);
    });
}

async fn load() {
    let user = host::user();
    with(|s| s.model.user = user.clone());
    if user.is_empty() {
        return;
    }
    // (A view talks only to its own app's plugin: the plugin asks the registry.)
    let rows: Vec<Shared> = match plugin().shared().await {
        Ok(rows) => rows,
        Err(error) => return with(|s| s.model.failed = Some(error.text().to_string())),
    };
    let mut accounts = Vec::new();
    for row in &rows {
        let record = plugin().record(row.account.clone()).await.ok().flatten();
        let open = plugin()
            .proposals_of(row.account.clone())
            .await
            .map_err(|e| e.text().to_string());
        accounts.push(Account {
            name: row.account.clone(),
            level: row.level.clone(),
            via: row.via.clone(),
            record,
            open,
        });
    }
    // The accounts of the screen that have no name yet, named by the plugin: ONE asking for the whole screen.
    // (Where the names cannot be had, the screen is shown as it was read.)
    let texts = unnamed(&mut accounts);
    if !texts.is_empty() {
        if let Ok(names) = plugin().names(texts.clone()).await {
            if names.len() == texts.len() {
                name(&mut accounts, &texts, &names);
            }
        }
    }
    with(|s| {
        s.model.failed = None;
        s.model.accounts = Some(accounts);
        let last = shown(&s.model).len().saturating_sub(1);
        s.model.selected = s.model.selected.min(last);
    });
}

async fn approve() {
    let (id, and_send) = match with(|s| to_approve(&s.model)) {
        Ok(what) => what,
        Err(why) => return with(|s| s.model.said = Some(why)),
    };
    with(|s| s.model.said = Some(format!("Approving proposal {id}…")));
    redraw();
    let not_approved =
        |error: pcp::Error| format!("Proposal {id} was not approved: {}", error.text());
    let said = if and_send {
        match plugin().approve_and_send(id).await {
            Ok(became) => approved_words(id, &became),
            Err(error) => not_approved(error),
        }
    } else {
        match plugin().approve(id).await {
            Ok(true) => format!(
                "You approved proposal {id}. It has the approvals it needs: select it and press s to send it."
            ),
            Ok(false) => format!("You approved proposal {id}. It still needs others."),
            Err(error) => not_approved(error),
        }
    };
    load().await;
    with(|s| s.model.said = Some(said));
}

async fn send() {
    let id = match with(|s| to_send(&s.model)) {
        Ok(id) => id,
        Err(why) => return with(|s| s.model.said = Some(why)),
    };
    with(|s| s.model.said = Some(format!("Sending proposal {id}…")));
    redraw();
    let said = match plugin().send(id).await {
        Ok(()) => format!("Proposal {id} was sent."),
        Err(error) => format!("Proposal {id} was not sent: {}", error.text()),
    };
    load().await;
    with(|s| s.model.said = Some(said));
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|s| match &mut s.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                s.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(HINT.to_string());
            load().await;
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        match key.code.as_str() {
            "Esc" | "q" => term::client().quit(),
            "d" => with(|s| s.model.details = !s.model.details),
            "r" => {
                with(|s| s.model.said = None);
                load().await
            }
            "Up" | "k" => with(|s| s.model.selected = s.model.selected.saturating_sub(1)),
            "Down" | "j" => with(|s| {
                let last = shown(&s.model).len().saturating_sub(1);
                s.model.selected = (s.model.selected + 1).min(last);
            }),
            "a" => approve().await,
            "s" => send().await,
            _ => {}
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
