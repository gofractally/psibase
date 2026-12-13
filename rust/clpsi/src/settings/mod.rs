//! `clpsi settings` and `clpsi activity`: Home's Settings, in a terminal.
//! The design, and what is the same setting as the web's, is in
//! `rust/clpsi/SETTINGS.md`.
//!
//! ```text
//! clpsi settings                      the sections
//! clpsi settings <section>            one section: general apps limits activity keys connections vault
//! clpsi settings <section> <words…>   a press: the command a row shows under itself
//! clpsi activity [--app …] [--state …] [--search …]      the list of what was signed
//! clpsi activity <id>                 one entry whole
//! clpsi activity staged <id> [accept|reject]
//! clpsi settings screens              every screen, in every scenario of the dummy hooks, at 80 and 120 columns
//! ```
//!
//! `--mock empty|typical|heavy|as-web` draws any of them from the dummy hooks
//! (`dummy.rs`) instead of this terminal's (`real.rs`); `--width <n>`
//! draws for that many columns.
//!
//! The parts: `hooks.rs` (what a screen asks), `screens.rs` (the screens),
//! `text.rs` (blocks to lines, colour), `spend.rs` (Home's rules for a
//! limit), and here: the frame around a screen, and what a press does.

pub mod dummy;
pub mod hooks;
pub mod panel;
pub mod real;
pub mod said;
pub mod screens;
pub mod spend;
pub mod text;

use hooks::*;
use screens::{Filter, Only, Section, SECTIONS};
use text::{beside, lay, span, width_of, Line, Paint, Tone};

/// What is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Overview,
    /// A section; `true`: with the question a press asked first ("Clear all … entries?").
    Section(&'static str, bool),
    Activity(Filter),
    Entry(String),
    Staged(u32),
}

/// From this many columns on, the sections stand down the side with one
/// open beside them (the web's wide frame); under it, the list, or one
/// section with the way back (its narrow one).
pub const WIDE: usize = 100;
const SIDE: usize = 16;
/// Lines are not laid wider than this, however wide the terminal: words are read, not scanned.
pub const WIDEST: usize = 120;
pub const NARROWEST: usize = 40;

fn titled(mut left: Line, who: &str, width: usize) -> Line {
    let gap = width.saturating_sub(width_of(&left) + unicode_width::UnicodeWidthStr::width(who));
    if gap >= 2 {
        left.push(span(" ".repeat(gap), Tone::Plain));
        left.push(span(who, Tone::Dim));
    }
    left
}

fn body(hooks: &dyn Hooks, id: &str, asking: bool) -> Vec<text::Block> {
    match id {
        "general" => screens::general(hooks),
        "apps" => screens::apps(hooks),
        "limits" => screens::limits(hooks),
        "activity" => screens::activity_section(hooks, asking),
        "keys" => screens::keys(hooks),
        "connections" => screens::connections(hooks),
        _ => screens::vault(hooks),
    }
}

/// What a place holds, before it is laid out. (Wide, "the sections" is the first of them, open.)
pub fn blocks(hooks: &dyn Hooks, place: &Place) -> Vec<text::Block> {
    match place {
        Place::Overview => screens::overview(),
        Place::Section(id, asking) => body(hooks, id, *asking),
        Place::Activity(filter) => screens::activity_page(hooks, filter),
        Place::Entry(id) => screens::entry_page(hooks, id),
        Place::Staged(id) => screens::staged_page(hooks, *id),
    }
}

fn section_head(section: &Section, width: usize) -> Vec<Line> {
    let mut out = text::words(section.name, width, Tone::Bold);
    out.extend(text::words(
        &format!("{}.", section.about),
        width,
        Tone::Dim,
    ));
    out.push(vec![]);
    out
}

/// The place, as lines for a terminal `width` columns wide.
pub fn draw(hooks: &dyn Hooks, place: &Place, width: usize) -> Vec<Line> {
    let width = width.clamp(NARROWEST, WIDEST);
    let session = hooks.session();
    let Some(account) = session.account else {
        return lay(&[text::said("Nobody is signed in on this terminal. Settings are an account's: run clpsi, and choose Sign in.")], width);
    };
    let who = format!("@{account} on {}", session.network);
    let bold = |words: &str| vec![span(words, Tone::Bold)];
    let back = |to: &str| vec![span(format!("< {to}"), Tone::Dim)];
    let mut out: Vec<Line> = Vec::new();
    match place {
        Place::Overview | Place::Section(..) if width >= WIDE => {
            // (Wide: the list down the side, and a section open beside it. With none named, the first.)
            let (id, asking) = match place {
                Place::Section(id, asking) => (*id, *asking),
                _ => (SECTIONS[0].id, false),
            };
            let Some(section) = screens::section(id) else {
                return out;
            };
            out.push(titled(bold("Settings"), &who, width));
            out.push(vec![]);
            let side: Vec<Line> = SECTIONS
                .iter()
                .map(|one| {
                    if one.id == id {
                        vec![span(format!("> {}", one.name), Tone::Bold)]
                    } else {
                        vec![span(format!("  {}", one.name), Tone::Plain)]
                    }
                })
                .collect();
            let mut pane = section_head(section, width - SIDE - 2);
            pane.extend(lay(
                &blocks(hooks, &Place::Section(id, asking)),
                width - SIDE - 2,
            ));
            out.extend(beside(side, SIDE, pane));
        }
        Place::Overview => {
            out.push(titled(bold("Settings"), &who, width));
            out.push(vec![]);
            out.extend(lay(&blocks(hooks, place), width));
        }
        Place::Section(id, _) => {
            let Some(section) = screens::section(id) else {
                return out;
            };
            out.push(titled(back("Settings"), &who, width));
            out.extend(section_head(section, width));
            out.extend(lay(&blocks(hooks, place), width));
        }
        Place::Activity(_) => {
            out.push(titled(bold("Activity"), &who, width));
            out.extend(text::words(
                "Every transaction this terminal signed for you, from every app.",
                width,
                Tone::Dim,
            ));
            out.push(vec![]);
            out.extend(lay(&blocks(hooks, place), width));
        }
        Place::Entry(_) | Place::Staged(_) => {
            out.push(titled(back("Activity"), &who, width));
            out.extend(lay(&blocks(hooks, place), width));
        }
    }
    out
}

// ------------------------------------------------------------- the presses

/// The commands a place shows, each with the block it stands under: a row's press, a
/// choice's, and a note that is a command ("$ clpsi …").
pub fn commands(blocks: &[text::Block]) -> Vec<(usize, String)> {
    blocks
        .iter()
        .enumerate()
        .filter_map(|(n, block)| match block {
            text::Block::Row(row) => Some((n, row.command.clone())),
            text::Block::Choice { command, .. } => Some((n, command.clone())),
            text::Block::Said(words, _) => words
                .strip_prefix("$ ")
                .map(|command| (n, command.to_string())),
            _ => None,
        })
        .filter(|(_, command)| !command.is_empty())
        .collect()
}

/// A command as a screen shows it and a person types it, `clpsi settings …` or
/// `clpsi activity …`, run against the hooks. (The full-screen Settings presses a
/// row by running the line under it; `clpsi` itself parses its arguments with clap.)
pub fn run_line(
    hooks: &mut dyn Hooks,
    line: &str,
    secret: &mut dyn FnMut(&str) -> Result<String, String>,
) -> Answer<Shown> {
    let not_one = || Fault::Said(format!("Not a command of Settings: {line}"));
    let mut words: Vec<&str> = line.split_whitespace().collect();
    if words.len() < 2 || words.remove(0) != "clpsi" {
        return Err(not_one());
    }
    let mut flag = |name: &str, takes: bool| -> Answer<Option<String>> {
        let Some(at) = words.iter().position(|word| *word == name) else {
            return Ok(None);
        };
        words.remove(at);
        if !takes {
            return Ok(Some(String::new()));
        }
        if at >= words.len() {
            return Err(Fault::Said(format!("{name} takes something after it.")));
        }
        Ok(Some(words.remove(at).to_string()))
    };
    let (yes, via) = (flag("--yes", false)?.is_some(), flag("--via", true)?);
    let (app, state, search) = (
        flag("--app", true)?,
        flag("--state", true)?,
        flag("--search", true)?,
    );
    match words.remove(0) {
        "settings" => settings(
            hooks,
            &words,
            &mut With {
                yes,
                via: via.as_deref(),
                secret,
            },
        ),
        "activity" => activity(
            hooks,
            &words,
            Filter {
                app,
                only: only_of(state.as_deref())?,
                search: search.unwrap_or_default(),
            },
        ),
        _ => Err(not_one()),
    }
}

/// What a press left to show: where, and what it says it did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub place: Place,
    pub said: Option<String>,
}

/// What a press may need besides its words.
pub struct With<'a> {
    /// `--yes`: the answer to a question a press asks first.
    pub yes: bool,
    /// `--via <app>`: the app whose plugin contacts an outside host, where it is another.
    pub via: Option<&'a str>,
    /// Asks the person for a secret on the terminal (a relay's password). Never an argument.
    pub secret: &'a mut dyn FnMut(&str) -> Result<String, String>,
}

fn usage(section: &str, takes: &str) -> Fault {
    Fault::Said(format!("clpsi settings {section} takes: {takes}"))
}
fn on_off(word: &str) -> Option<bool> {
    match word {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}
/// An app is named by its account.
fn app(name: &str) -> Answer<&str> {
    match psibase::AccountNumber::from_exact(name) {
        Ok(number) if number.value != 0 => Ok(name),
        _ => Err(Fault::Said(format!("{name} is not an app's account."))),
    }
}
/// The three words of a limit, as typed: PSI, the period, and a rate or nothing.
fn typed_limit(budget: &str, period: &str, rate: Option<&str>) -> Answer<Limit> {
    let per = spend::period_of(period).unwrap_or(0);
    // (A rate that is no whole number is refused in the same words as one out of range.)
    let rate = rate.map(|typed| typed.parse::<i64>().unwrap_or(-1));
    match spend::limit_fault(budget, per, rate) {
        Some(fault) => Err(Fault::Said(fault)),
        None => Ok(Limit {
            budget: budget.to_string(),
            per,
            rate: rate.map(|rate| rate as u32),
            ask: false,
        }),
    }
}

/// What is not there while the vault has no lock of its own (`real.rs Today`).
const NO_LOCK: &str = "a vault password. This terminal's vault has no lock of its own yet";

/// The shortest and the longest the vault may stay unlocked without use.
pub const IDLE_LEAST: u64 = 30;
pub const IDLE_MOST: u64 = 86400;

/// `clpsi settings <words…>`: the place asked for, after the press if the words are one.
pub fn settings(hooks: &mut dyn Hooks, words: &[&str], with: &mut With) -> Answer<Shown> {
    let Some((&id, press)) = words.split_first() else {
        return Ok(Shown {
            place: Place::Overview,
            said: None,
        });
    };
    let Some(section) = screens::section(id) else {
        return Err(Fault::Said(format!(
            "Settings has no section \"{id}\". Its sections: {}.",
            SECTIONS
                .iter()
                .map(|one| one.id)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    };
    let id = section.id;
    let mut said = None;
    let mut asking = false;
    if !press.is_empty() && hooks.session().account.is_none() {
        return Err(Fault::Said("Nobody is signed in on this terminal.".into()));
    }
    match (id, press) {
        (_, []) => {}
        ("general", ["appearance", look]) => hooks.set_appearance(Look::of(look).ok_or_else(|| usage(id, "appearance dark|auto|light"))?)?,
        ("general", _) => return Err(usage(id, "appearance dark|auto|light")),

        ("apps", [kind @ ("reach" | "ring" | "media"), name, switch]) => {
            let kind = match *kind {
                "reach" => GrantKind::Reach,
                "ring" => GrantKind::Ring,
                _ => GrantKind::Media,
            };
            hooks.set_grant(kind, app(name)?, on_off(switch).ok_or_else(|| usage(id, "reach|ring|media <app> on|off"))?)?
        }
        ("apps", ["remove-host", name, domain]) => hooks.remove_host(app(name)?, domain)?,
        ("apps", _) => return Err(usage(id, "reach|ring|media <app> on|off, or: remove-host <app> <host>")),

        ("limits", ["app", name, "default"]) => hooks.set_spend(app(name)?, None)?,
        ("limits", ["app", name, "always-ask"]) => {
            // (Its budget is kept as it is, for when "always ask" is taken off again.)
            let now = hooks.spends()?.into_iter().find(|spend| spend.app == *name).and_then(|spend| spend.limit);
            let limit = match now {
                Some(limit) => limit,
                None => hooks.spend_default()?,
            };
            hooks.set_spend(app(name)?, Some(Limit { ask: true, ..limit }))?
        }
        ("limits", ["app", name, budget, period, rate @ ..]) if rate.len() <= 1 => hooks.set_spend(app(name)?, Some(typed_limit(budget, period, rate.first().copied())?))?,
        ("limits", ["all", budget, period, above]) => {
            let limit = typed_limit(budget, period, None)?;
            if let Some(fault) = spend::amount_fault(above) {
                return Err(Fault::Said(fault));
            }
            hooks.set_spend_all(&limit.budget, limit.per, above)?
        }
        ("limits", ["new-app", budget, period, rate @ ..]) if rate.len() <= 1 => hooks.set_spend_default(typed_limit(budget, period, rate.first().copied())?)?,
        ("limits", _) => return Err(usage(id, "app <app> <PSI> hour|day|week [transactions a minute], app <app> always-ask|default, all <PSI> hour|day|week <ask above, PSI>, or: new-app <PSI> hour|day|week [transactions a minute]")),

        ("activity", ["describe-first", switch]) => hooks.set_describe_first(on_off(switch).ok_or_else(|| usage(id, "describe-first on|off"))?)?,
        ("activity", ["keep", days, entries]) => {
            let (days, entries) = (days.parse::<i64>().unwrap_or(-1), entries.parse::<i64>().unwrap_or(-1));
            if let Some(fault) = spend::keep_fault(days, entries) {
                return Err(Fault::Said(fault));
            }
            hooks.set_activity_keeping(days as u32, entries as u32)?
        }
        ("activity", ["clear"]) => {
            let held = hooks.activity_keeping()?.held.unwrap_or(0);
            if held == 0 {
                return Err(Fault::Said("There is nothing to clear.".into()));
            }
            if with.yes {
                hooks.clear_activity()?;
                said = Some("Cleared.".to_string());
            } else {
                // (Asked first, as the web asks: nothing is cleared by this.)
                asking = true;
            }
        }
        ("activity", _) => return Err(usage(id, "describe-first on|off, keep <days> <entries>, or: clear")),

        ("keys", ["remove", name]) => {
            hooks.remove_key(app(name)?)?;
            said = Some(format!("Removed in {name}. One transaction of your account's, paid from your fuel."));
        }
        ("keys", ["publish-again", name]) => {
            hooks.publish_again(app(name)?)?;
            said = Some(format!("{name} may publish your key again: it goes with the next thing you do there. Nothing was sent now."));
        }
        ("keys", _) => return Err(usage(id, "remove <app>, or: publish-again <app>")),

        ("connections", ["remove-host", name, host]) => hooks.outside_remove(app(name)?, app(with.via.unwrap_or(name))?, host)?,
        ("connections", ["relay-only", switch]) => {
            let relay_only = on_off(switch).ok_or_else(|| usage(id, "relay-only on|off"))?;
            let relays = hooks.connections()?.relays;
            hooks.set_relays(Relays { relay_only, ..relays })?
        }
        ("connections", ["first", which @ ("host" | "own")]) => {
            let relays = hooks.connections()?.relays;
            hooks.set_relays(Relays { first: if *which == "host" { First::Host } else { First::Own }, ..relays })?
        }
        ("connections", ["server", url, what @ ("on" | "off" | "remove" | "test")]) => {
            let mut relays = hooks.connections()?.relays;
            if !relays.servers.iter().any(|server| server.url == *url) {
                return Err(Fault::Said(format!("{url} is not in your list of servers.")));
            }
            match *what {
                "test" => said = Some(hooks.test_relay(url)?.words),
                "remove" => {
                    relays.servers.retain(|server| server.url != *url);
                    hooks.set_relays(relays)?
                }
                switch => {
                    for server in relays.servers.iter_mut().filter(|server| server.url == *url) {
                        server.on = switch == "on";
                    }
                    hooks.set_relays(relays)?
                }
            }
        }
        ("connections", ["add", url, username @ ..]) if username.len() <= 1 => {
            // (Asked of the hooks first: where connections are not built, nobody is asked for a password.)
            hooks.connections()?;
            let username = username.first().copied().unwrap_or("");
            let credential = if username.is_empty() { String::new() } else { (with.secret)(&format!("Password for {username} at {url}: ")).map_err(Fault::Said)? };
            hooks.add_relay(url, username, &credential)?
        }
        ("connections", _) => return Err(usage(id, "remove-host <app> <host> [--via <app>], relay-only on|off, first host|own, server <address> on|off|test|remove, or: add <address> [username]")),

        ("vault", ["lock"]) => said = Some(hooks.vault_lock()?),
        ("vault", ["unlock"]) => {
            // (Everything that would refuse is looked at BEFORE the question: nobody types a password that goes nowhere.)
            let vault = hooks.vault()?;
            if !vault.gated {
                return Err(Fault::not_yet(NO_LOCK));
            }
            if !vault.status.has_password {
                return Err(Fault::Said("The vault has no password yet. Set one: clpsi settings vault password".into()));
            }
            if !vault.status.locked {
                return Err(Fault::Said("It is unlocked already.".into()));
            }
            let password = (with.secret)("Vault password: ").map_err(Fault::Said)?;
            hooks.vault_unlock(&password)?;
            said = Some("Unlocked.".to_string());
        }
        ("vault", ["password"]) => {
            let vault = hooks.vault()?;
            if !vault.gated {
                return Err(Fault::not_yet(NO_LOCK));
            }
            let old = if vault.status.has_password { (with.secret)("The vault's password now: ").map_err(Fault::Said)? } else { String::new() };
            let new = (with.secret)("New vault password: ").map_err(Fault::Said)?;
            let again = (with.secret)("New vault password, again: ").map_err(Fault::Said)?;
            if new.is_empty() {
                return Err(Fault::Said("A vault password cannot be empty. Nothing was changed.".into()));
            }
            if new != again {
                return Err(Fault::Said("The two were not the same. Nothing was changed.".into()));
            }
            hooks.set_vault_password(&old, &new)?;
            said = Some("The vault has its new password. clpsi does not store it, and nobody can bring it back for you.".to_string());
        }
        ("vault", ["idle", seconds]) => match seconds.parse::<u64>() {
            Ok(seconds) if (IDLE_LEAST..=IDLE_MOST).contains(&seconds) => hooks.set_vault_idle(seconds)?,
            _ => return Err(Fault::Said(format!("Type a whole number of seconds, from {IDLE_LEAST} to {IDLE_MOST} (a day)."))),
        },
        ("vault", ["sign-out"]) => {
            hooks.sign_out()?;
            return Ok(Shown { place: Place::Overview, said: Some("Signed out of this terminal. The vault is locked.".into()) });
        }
        _ => return Err(usage(id, "lock, unlock, password, idle <seconds>, or: sign-out")),
    }
    Ok(Shown {
        place: Place::Section(id, asking),
        said,
    })
}

/// `clpsi activity <words…>`.
pub fn activity(hooks: &mut dyn Hooks, words: &[&str], filter: Filter) -> Answer<Shown> {
    const TAKES: &str =
        "clpsi activity takes: nothing, an entry's id, or: staged <number> [accept|reject]";
    let number = |typed: &str| typed.parse::<u32>().map_err(|_| Fault::Said(TAKES.into()));
    match words {
        [] => Ok(Shown {
            place: Place::Activity(filter),
            said: None,
        }),
        ["staged", id] => Ok(Shown {
            place: Place::Staged(number(id)?),
            said: None,
        }),
        ["staged", id, answer @ ("accept" | "reject")] => {
            hooks.answer_staged(number(id)?, *answer == "accept")?;
            Ok(Shown {
                place: Place::Staged(number(id)?),
                said: None,
            })
        }
        [id] if *id != "staged" => Ok(Shown {
            place: Place::Entry(id.to_string()),
            said: None,
        }),
        _ => Err(Fault::Said(TAKES.into())),
    }
}

/// `--state failed|refused|open`.
pub fn only_of(word: Option<&str>) -> Answer<Only> {
    match word {
        None | Some("all") => Ok(Only::All),
        Some("failed") => Ok(Only::Failed),
        Some("refused") => Ok(Only::Refused),
        Some("open") => Ok(Only::Open),
        Some(other) => Err(Fault::Said(format!(
            "--state takes failed, refused or open, not {other}"
        ))),
    }
}

// ------------------------------------------------------- every screen, shown

/// Every place there is to look at, for a set of hooks: each section, the
/// question before clearing, the list with a filter, an entry of each
/// outcome, each staged transaction.
pub fn places(hooks: &dyn Hooks) -> Vec<(String, Place)> {
    let mut out = vec![("settings".to_string(), Place::Overview)];
    for section in &SECTIONS {
        out.push((
            format!("settings {}", section.id),
            Place::Section(section.id, false),
        ));
    }
    out.push((
        "settings activity clear".into(),
        Place::Section("activity", true),
    ));
    out.push(("activity".into(), Place::Activity(Filter::default())));
    let rows = hooks.activity(100, None).unwrap_or_default();
    if !rows.is_empty() {
        out.push((
            "activity --state failed".into(),
            Place::Activity(Filter {
                only: Only::Failed,
                ..Filter::default()
            }),
        ));
        out.push((
            "activity --search nothing-matches".into(),
            Place::Activity(Filter {
                search: "nothing-matches".into(),
                ..Filter::default()
            }),
        ));
    }
    // (One entry of each outcome there is.)
    let mut seen = Vec::new();
    for row in &rows {
        if !seen.contains(&row.outcome) {
            seen.push(row.outcome);
            out.push((format!("activity {}", row.id), Place::Entry(row.id.clone())));
        }
    }
    for one in hooks.staged().unwrap_or_default() {
        out.push((format!("activity staged {}", one.id), Place::Staged(one.id)));
    }
    out
}

/// `clpsi settings screens`: every place, in each scenario of the dummy
/// hooks, at each width, each under a line that says which it is.
pub fn all_screens(scenarios: &[dummy::Scenario], widths: &[usize], paint: Paint) -> String {
    let mut out = String::new();
    for scenario in scenarios {
        let hooks = dummy::Dummy::new(*scenario);
        for (name, place) in places(&hooks) {
            for width in widths {
                out.push_str(&format!("{}\n", "=".repeat(*width)));
                out.push_str(&format!(
                    "clpsi {name} --mock {} --width {width}\n",
                    scenario.name()
                ));
                out.push_str(&format!("{}\n", "=".repeat(*width)));
                out.push_str(&text::write(&draw(&hooks, &place, *width), paint));
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
