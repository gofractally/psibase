//! THE SCREENS: Home's Settings and Activity, in a terminal. Each is a
//! function of the hooks and nothing else, and answers blocks (`text.rs`).
//!
//! The sections, their names, their order and their words are the web's
//! (`packages/user/Home/ui/src/settings/settings.ts`, `limits.ts`,
//! `connections.ts`, `outside-hosts.ts`, `activity.ts`); SETTINGS.md
//! lists, section by section, what is the same and what a terminal says
//! differently and why. One section is the terminal's own: Vault.
//!
//! A row's press is a command, shown under the row. Every command shown
//! is one `super::change` takes.

use super::hooks::*;
use super::spend::{app_name, limit_line, number, period_name, reached, thousands, until};
use super::text::{head, later, said, Block, Mark, Row, Tone, NOT_IN_FORCE};
use chrono::{DateTime, Datelike, FixedOffset, TimeZone};

pub struct Section {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
}

/// The web's six, in its order, and then the terminal's own.
pub const SECTIONS: [Section; 7] = [
    Section {
        id: "general",
        name: "General",
        about: "Appearance, installing, where apps open",
    },
    Section {
        id: "apps",
        name: "Apps",
        about: "What each app may do while closed, and whom it may contact",
    },
    Section {
        id: "limits",
        name: "Fuel limits",
        about: "What each app may use of your fuel without asking",
    },
    Section {
        id: "activity",
        name: "Activity",
        about: "What this terminal keeps of the transactions it signed",
    },
    Section {
        id: "keys",
        name: "Published keys",
        about: "The keys others seal messages to you with",
    },
    Section {
        id: "connections",
        name: "Connections",
        about: "The servers that help two devices reach each other",
    },
    Section {
        id: "vault",
        name: "Vault",
        about: "This terminal's keys: locked or unlocked, how long they stay unlocked, signing out",
    },
];

pub fn section(id: &str) -> Option<&'static Section> {
    SECTIONS.iter().find(|section| section.id == id)
}

fn alert(fault: &Fault) -> Block {
    Block::Said(
        fault.words(),
        if fault.is_not_yet() {
            Tone::Plain
        } else {
            Tone::Bad
        },
    )
}
/// A hook failed: why; or, where nothing answers it yet, that, with what will stand here.
fn failed(fault: &Fault, words: &str) -> Block {
    if fault.is_not_yet() {
        later(words)
    } else {
        alert(fault)
    }
}
fn command(text: impl Into<String>) -> Block {
    Block::Said(format!("$ {}", text.into()), Tone::Dim)
}

// ------------------------------------------------------------------ times

fn at(hooks: &dyn Hooks, ms: i64) -> DateTime<FixedOffset> {
    let offset = FixedOffset::east_opt(hooks.now().1 * 60)
        .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    offset
        .timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(|| offset.timestamp_opt(0, 0).unwrap())
}
fn clock(hooks: &dyn Hooks, ms: i64) -> String {
    at(hooks, ms).format("%H:%M").to_string()
}
fn whole(hooks: &dyn Hooks, ms: i64) -> String {
    at(hooks, ms).format("%b %-d, %Y, %H:%M:%S").to_string()
}
fn day(hooks: &dyn Hooks, ms: i64) -> String {
    at(hooks, ms).format("%b %-d, %Y").to_string()
}
fn day_of(hooks: &dyn Hooks, ms: i64) -> String {
    let then = at(hooks, ms).date_naive();
    let today = at(hooks, hooks.now().0).date_naive();
    match (today - then).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => format!(
            "{}, {} {}",
            then.format("%A"),
            then.format("%B"),
            then.day()
        ),
    }
}
fn short(hex: &str) -> String {
    if hex.chars().count() <= 17 {
        return hex.to_string();
    }
    let chars: Vec<char> = hex.chars().collect();
    format!(
        "{}…{}",
        chars[..8].iter().collect::<String>(),
        chars[chars.len() - 8..].iter().collect::<String>()
    )
}

// --------------------------------------------------------------- overview

/// `clpsi settings`: the sections, each with what it holds and how it is opened.
pub fn overview() -> Vec<Block> {
    SECTIONS
        .iter()
        .map(|section| {
            Block::Row(
                Row::new(Mark::Go, section.name, section.about)
                    .command(format!("clpsi settings {}", section.id)),
            )
        })
        .collect()
}

// ---------------------------------------------------------------- general

pub fn general(hooks: &dyn Hooks) -> Vec<Block> {
    let session = hooks.session();
    let (look, kept, favourites) = match (hooks.appearance(), hooks.kept(), hooks.favourites()) {
        (Ok(look), Ok(kept), Ok(favourites)) => (look, kept, favourites),
        (Err(fault), _, _) | (_, Err(fault), _) | (_, _, Err(fault)) => return vec![alert(&fault)],
    };
    let who = session.account.unwrap_or_default();
    vec![
        head("Appearance"),
        Block::Choice { label: String::new(), options: Look::ALL.iter().map(|one| (one.name().to_string(), *one == look)).collect(), command: "clpsi settings general appearance dark|auto|light".into() },
        said(match look {
            Look::Auto => "As each device is set, in every app.".to_string(),
            other => format!("{}, in every app.", other.name()),
        }),
        Block::Said("Your apps' pages follow this in a browser. A terminal keeps its own colours: clpsi does not change them.".into(), Tone::Dim),
        head("On this network"),
        Block::Row(Row::new(
            Mark::Item,
            "Favourite apps",
            match favourites {
                Some(list) if !list.is_empty() => format!("{}. Which apps the network's button lists first: starred in Home", list.iter().map(|app| format!("@{app}")).collect::<Vec<_>>().join(", ")),
                Some(_) => "None. Which apps the network's button lists first: starred in Home".to_string(),
                None => "Not chosen yet. Which apps the network's button lists first: starred in Home".to_string(),
            },
        )),
        Block::Row(Row::new(Mark::Item, format!("Ways to use {}", session.network), "Web, installed, or the desktop app: what each gives. A page of Home's, read in a browser")),
        Block::Row(Row::new(Mark::Item, format!("Install {}", session.network), "In a browser, from Home's Settings. A terminal has nothing to install")),
        said(if kept { "Kept in your files, sealed with your passkey: the same wherever you sign in.".to_string() } else { format!("Kept on this terminal, for @{who} only.") }),
    ]
}

// ------------------------------------------------------------------- apps

pub fn apps(hooks: &dyn Hooks) -> Vec<Block> {
    let grants = match hooks.grants() {
        Ok(grants) => grants,
        Err(fault) => return vec![alert(&fault)],
    };
    let mut out = Vec::new();
    let mut group = |title: &str, kind: &str, rows: &[GrantRow], yes: &str, no: &str| {
        if rows.is_empty() {
            return;
        }
        out.push(head(title));
        for row in rows {
            out.push(Block::Row(
                Row::switch(
                    row.on,
                    app_name(&row.app, &row.name),
                    if row.on { yes } else { no },
                )
                .command(format!(
                    "clpsi settings apps {kind} {} {}",
                    row.app,
                    if row.on { "off" } else { "on" }
                )),
            ));
        }
    };
    group(
        "May reach you when closed",
        "reach",
        &grants.reach,
        "People can reach you here while it is closed",
        "Only while you have it open",
    );
    group(
        "May ring you",
        "ring",
        &grants.ring,
        "Rings here when somebody calls and it is closed. It may also reach you while closed",
        "Does not ring while it is closed",
    );
    group(
        "May use the camera and microphone",
        "media",
        &grants.media,
        "For calls. Your browser still asks you first",
        "Not allowed. Holds from the next time it is opened",
    );
    if !grants.hosts.is_empty() {
        out.push(head("May contact hosts outside this network"));
        for row in &grants.hosts {
            out.push(Block::Row(
                Row::new(
                    Mark::Item,
                    row.domain.clone(),
                    format!(
                        "{} keeps files there. They stay there if you remove this",
                        app_name(&row.app, &row.name)
                    ),
                )
                .end("Remove", true)
                .command(format!(
                    "clpsi settings apps remove-host {} {}",
                    row.app, row.domain
                )),
            ));
        }
    }
    if out.is_empty() {
        out.push(Block::Empty(
            "None of your apps has asked for anything yet. An app that wants to reach you while closed, ring, use the camera or contact a host outside this network asks first, and its switch then stands here.".into(),
        ));
    }
    out
}

// ------------------------------------------------------------ fuel limits

pub fn limits(hooks: &dyn Hooks) -> Vec<Block> {
    let (spends, proposed, every, enforced) = match (
        hooks.spends(),
        hooks.spend_default(),
        hooks.spend_all(),
        hooks.limits_enforced(),
    ) {
        (Ok(spends), Ok(proposed), Ok(every), Ok(enforced)) => (spends, proposed, every, enforced),
        (Err(fault), _, _, _)
        | (_, Err(fault), _, _)
        | (_, _, Err(fault), _)
        | (_, _, _, Err(fault)) => return vec![alert(&fault)],
    };
    let now = hooks.now().0;
    let mut out = Vec::new();
    // (No figure of use where nothing counts it: the limits are shown as what they are, saved.)
    match (&every.spent, enforced) {
        (Some(spent), true) => {
            let all_reached = number(spent) >= number(&every.budget);
            let part = if number(&every.budget) > 0.0 { number(spent) / number(&every.budget) } else { 0.0 };
            out.push(Block::Meter {
                label: if all_reached { "All apps together: limit reached".into() } else { format!("All apps together, this {}", period_name(every.per)) },
                words: format!("{spent} of {} PSI", every.budget),
                part,
                reached: all_reached,
            });
            out.push(said(match every.period_ends {
                Some(ends) => format!("The {} ends in {}.", period_name(every.per), until(ends, now)),
                None => "Nothing has been sent in it yet.".to_string(),
            }));
            // (Each app with a limit as a bar, the most used first.)
            let mut bars: Vec<&Spend> = spends.iter().filter(|spend| spend.spent.is_some() && spend.limit.as_ref().is_some_and(|limit| !limit.ask && number(&limit.budget) > 0.0)).collect();
            bars.sort_by(|a, b| number(b.spent.as_deref().unwrap_or("0")).total_cmp(&number(a.spent.as_deref().unwrap_or("0"))));
            for spend in bars {
                let (limit, spent) = (spend.limit.as_ref().unwrap(), spend.spent.as_deref().unwrap());
                let part = number(spent) / number(&limit.budget);
                out.push(Block::Meter { label: format!("@{}", spend.app), words: format!("{spent} of {} PSI", limit.budget), part, reached: part >= 1.0 });
            }
        }
        _ => out.push(Block::Lead(
            NOT_IN_FORCE,
            "What you set here is kept with your settings. clpsi does not yet count what each app uses or hold an app to its limit, so nothing here shows use, and no app is stopped or asked about by these limits yet.".into(),
        )),
    }
    if enforced {
        out.push(Block::Row(
            Row::new(
                Mark::Go,
                "See activity",
                "Every transaction this terminal signed, with what it used",
            )
            .command("clpsi activity"),
        ));
        out.push(said(
            "Past its limit an app waits and you are asked: no app can use more than you set here.",
        ));
    }
    out.push(head("All apps together"));
    out.push(Block::Facts(vec![
        (
            "Budget".into(),
            format!("{} PSI each {}", every.budget, period_name(every.per)),
        ),
        (
            "Ask above".into(),
            format!("{} PSI in one transaction", every.ask_above),
        ),
    ]));
    out.push(command(
        "clpsi settings limits all <PSI> hour|day|week <ask above, PSI>",
    ));
    out.push(said(if enforced {
        "One transaction estimated above that always asks first, whatever its app's budget."
    } else {
        "One transaction estimated above that is to ask first, whatever its app's budget."
    }));
    out.push(head("Each app"));
    if spends.is_empty() {
        out.push(Block::Empty(if enforced {
            "None of your apps has sent a transaction yet. Each asks before its first.".into()
        } else {
            "You have no apps yet.".into()
        }));
    }
    for spend in &spends {
        let row = match &spend.limit {
            // (Not approved yet: its next transaction is asked about.)
            None => Row::new(
                Mark::Item,
                app_name(&spend.app, &spend.name),
                "Not asked about yet: its first transaction asks you",
            ),
            Some(limit) => {
                let line = limit_line(limit, spend.spent.as_deref(), spend.period_ends, now);
                if reached(limit, spend.spent.as_deref()) {
                    Row::new(
                        Mark::Item,
                        app_name(&spend.app, &spend.name),
                        format!("Limit reached. {line}"),
                    )
                    .small_tone(Tone::Bad)
                } else {
                    Row::new(Mark::Item, app_name(&spend.app, &spend.name), line)
                }
            }
        };
        out.push(Block::Row(row));
    }
    if !spends.is_empty() {
        out.push(command(
            "clpsi settings limits app <app> <PSI> hour|day|week [transactions a minute]",
        ));
        out.push(command("clpsi settings limits app <app> always-ask"));
        out.push(command("clpsi settings limits app <app> default"));
        out.push(command("clpsi activity --app <app>"));
    }
    out.push(head("For a new app"));
    out.push(said(if enforced { "A new app always asks before its first transaction. The question then proposes this, and an app you never set a limit for has it:" } else { "An app you never set a limit for has this:" }));
    out.push(Block::Facts(vec![
        (
            "Budget".into(),
            format!("{} PSI each {}", proposed.budget, period_name(proposed.per)),
        ),
        (
            "At most".into(),
            proposed
                .rate
                .map_or("No limit on transactions a minute".to_string(), |rate| {
                    format!("{rate} transactions a minute")
                }),
        ),
    ]));
    out.push(command(
        "clpsi settings limits new-app <PSI> hour|day|week [transactions a minute]",
    ));
    out.push(said(if enforced {
        "Counted on this terminal, from the fuel each transaction really used. A transaction several apps take part in counts for the app whose view started it. The limits are kept in your files with your other settings."
    } else {
        "The limits are kept with your other settings."
    }));
    out
}

// --------------------------------------------------- activity, the section

const DAYS: [u32; 3] = [30, 90, 365];
const COUNTS: [u32; 3] = [1000, 5000, 20000];

/// `asking`: the person said "clear" and has not yet said yes.
pub fn activity_section(hooks: &dyn Hooks, asking: bool) -> Vec<Block> {
    let (keeping, first) = match (hooks.activity_keeping(), hooks.describe_first()) {
        (Ok(keeping), Ok(first)) => (keeping, first),
        (Err(fault), _) | (_, Err(fault)) => return vec![alert(&fault)],
    };
    // (A number the person keeps that is not one of the three offered is shown as theirs.)
    let options = |offered: &[u32], now: u32, unit: &str| {
        let mut all: Vec<u32> = offered.to_vec();
        if !all.contains(&now) {
            all.push(now);
            all.sort_unstable();
        }
        all.into_iter()
            .map(|n| (format!("{} {unit}", thousands(n as u64)), n == now))
            .collect::<Vec<_>>()
    };
    let held = keeping.held.unwrap_or(0);
    let mut out = vec![
        Block::Row(
            Row::new(
                Mark::Go,
                "See activity",
                match keeping.held {
                    None => "Not kept yet".to_string(),
                    Some(0) => "Nothing signed on this terminal yet".to_string(),
                    Some(held) => format!("{} entries", thousands(held)),
                },
            )
            .command("clpsi activity"),
        ),
        head("Before you approve"),
        Block::Row(
            Row::switch(
                first,
                "Show apps' descriptions before I approve",
                if first { "On a sheet, what each service says of its action stands open" } else { "Off: a sheet shows clpsi's own facts, and you may open what a service says" },
            )
            .command(format!("clpsi settings activity describe-first {}", if first { "off" } else { "on" })),
        ),
        said("Most transactions never show a sheet: within an app's budget they are sent, and appear in Activity with what their service says of them."),
        head("How long it is kept"),
        Block::Choice { label: "Keep entries for".into(), options: options(&DAYS, keeping.days, "days"), command: String::new() },
        Block::Choice { label: "Keep at most".into(), options: options(&COUNTS, keeping.entries, "entries"), command: "clpsi settings activity keep <days> <entries>".into() },
        said(format!("Whichever comes first. {}", if keeping.shared { "Shared between your devices — limits then count across all of them." } else { "Kept on this terminal." })),
    ];
    if asking && held > 0 {
        out.push(head(format!(
            "Clear all {} entries from this terminal?",
            thousands(held)
        )));
        out.push(said("The list cannot be brought back. Nothing on the network changes: what was sent stays sent. This does not change what each app has spent of its budget."));
        out.push(Block::Row(
            Row::new(Mark::Go, "Clear history", "").command("clpsi settings activity clear --yes"),
        ));
    } else if held > 0 {
        out.push(Block::Row(
            Row::new(Mark::Go, "Clear history", "").command("clpsi settings activity clear"),
        ));
    } else {
        out.push(Block::Row(Row::new(
            Mark::Item,
            "Clear history",
            "There is nothing to clear",
        )));
    }
    if keeping.held.is_none() {
        out.push(said("Not available yet: this terminal does not keep the list of what it signed yet. What you choose here is kept for when it does."));
    }
    out
}

// --------------------------------------------------------- published keys

pub fn keys(hooks: &dyn Hooks) -> Vec<Block> {
    let rows = match hooks.published_keys() {
        Ok(rows) => rows,
        Err(fault) => return vec![failed(&fault, "The keys your account has published in each app will stand here, each with the way to remove it.")],
    };
    if rows.is_empty() {
        return vec![Block::Empty("Your account has published no key in any app yet. An app publishes one with the first thing you do in it that needs one.".into())];
    }
    rows.iter()
        .map(|row| {
            let app = &row.app;
            Block::Row(match row.state {
                KeyState::Removed => Row::new(
                    Mark::Item,
                    format!("{app}: Removed"),
                    format!("You removed your key in {app}, and {app} is not let publish it again from this terminal. Allow it, and the key then goes with the next thing you do in {app}: nothing is sent now. (Another device of yours may still publish it.)"),
                )
                .end("Publish again", false)
                .command(format!("clpsi settings keys publish-again {app}")),
                KeyState::Other => Row::new(
                    Mark::Item,
                    format!("{app}: not this terminal's key"),
                    format!("The key published for you in {app} is not one this terminal made. If no other device of yours did, remove it."),
                )
                .end("Remove", true)
                .command(format!("clpsi settings keys remove {app}")),
                KeyState::Published => Row::new(
                    Mark::Item,
                    app.clone(),
                    format!("Others seal messages to you in {app} with this key. Remove it, and until {app} publishes it again, people who have not written to you there before reach you by your first-contact key."),
                )
                .end("Remove", true)
                .command(format!("clpsi settings keys remove {app}")),
            })
        })
        .collect()
}

// ------------------------------------------------------------ connections

fn host_words(host: &HostRelay) -> String {
    let name = host.name.clone().unwrap_or_else(|| "Your host".to_string());
    match (host.failure, host.offered) {
        (Some(HostFailure::NoAllowance), _) => format!("{name} has stopped its relay for you: you have used more there than you paid ahead plus what it lets you run up. Nothing is deleted. Pay ahead in Resources and it goes on."),
        (Some(HostFailure::Unreachable), _) => format!("{name} did not answer, so its relay is not used now. Your own servers are."),
        (None, true) => format!("{name} relays for you where two devices cannot reach each other. What it carries is counted as transfer, at {name}'s price. Its pass lasts an hour and is renewed by itself."),
        (None, false) => "Your host offers no relay yet.".to_string(),
    }
}

/// "May contact these hosts": the list of hosts outside the network that
/// the person let an app contact, as the client keeps it.
fn outside_hosts(hooks: &dyn Hooks) -> Vec<Block> {
    let mut out = vec![head("May contact these hosts")];
    match hooks.outside_list() {
        Err(fault) => {
            out.push(alert(&fault));
            if fault.is_not_yet() {
                out.push(said(
                    "An app still asks you before it contacts a host outside this network.",
                ));
            }
        }
        Ok(lines) if lines.is_empty() => out.push(said(
            "None. An app asks you before it contacts a host outside this network.",
        )),
        Ok(lines) => {
            for line in &lines {
                let through = if line.via != line.app {
                    format!(", through @{}", line.via)
                } else {
                    String::new()
                };
                let via = if line.via != line.app {
                    format!(" --via {}", line.via)
                } else {
                    String::new()
                };
                out.push(Block::Row(
                    Row::new(
                        Mark::Item,
                        line.host.clone(),
                        format!(
                            "@{}{through} may contact it. Allowed {}",
                            line.app,
                            day(hooks, line.at)
                        ),
                    )
                    .end("Remove", true)
                    .command(format!(
                        "clpsi settings connections remove-host {} {}{via}",
                        line.app, line.host
                    )),
                ));
            }
            out.push(said("Hosts outside this network that you let an app contact. Removing one stops the app from the next request on; what it keeps there stays there."));
        }
    }
    out
}

pub fn connections(hooks: &dyn Hooks) -> Vec<Block> {
    let now = match hooks.connections() {
        Ok(now) => now,
        Err(fault) => {
            let mut out = vec![failed(&fault, "Your own STUN and TURN servers, your host's relay and \"Relay only\" will be set here. Calls and direct connections are not part of clpsi yet.")];
            out.extend(outside_hosts(hooks));
            return out;
        }
    };
    let relays = &now.relays;
    let mut out = vec![
        said("Calls and direct messages go straight between two devices. Where the devices cannot reach each other, a server helps: a STUN server tells a device its address, a TURN relay passes the sealed data on."),
        head("Your host"),
        said(host_words(&now.host)),
        head("Your own servers"),
    ];
    if relays.servers.is_empty() {
        out.push(said("None. Nothing is preset: add a server only if you or someone you trust runs one, or you have an account with one."));
    }
    for server in &relays.servers {
        let what = if server.url.starts_with("stun:") {
            "STUN".to_string()
        } else {
            format!("Relay, as {}", server.username)
        };
        let test = now
            .tests
            .iter()
            .find(|(url, _)| *url == server.url)
            .map(|(_, verdict)| verdict);
        let result = test.map_or(
            if server.on {
                "On"
            } else {
                "Off: used by nothing"
            }
            .to_string(),
            |verdict| verdict.words.clone(),
        );
        let tone = match test.and_then(|verdict| verdict.ok) {
            Some(true) => Tone::Good,
            Some(false) => Tone::Bad,
            None => Tone::Dim,
        };
        out.push(Block::Row(
            Row::switch(server.on, server.url.clone(), format!("{what}. {result}"))
                .small_tone(tone)
                .command(format!(
                    "clpsi settings connections server {} {}|test|remove",
                    server.url,
                    if server.on { "off" } else { "on" }
                )),
        ));
    }
    out.push(head("Add a server"));
    out.push(command(
        "clpsi settings connections add <stun:|turn:|turns: address> [username]",
    ));
    out.push(said("A relay's password is asked for here, on clpsi's own question: it is not typed on the command line."));
    out.push(said(
        "A STUN server learns the address your device is seen at. A TURN relay sees the addresses of the people you call and how much is sent, never what is said: that stays sealed between the two devices. Adding a server sends it nothing; it is used when a call or a direct connection is made, and when you test it.",
    ));
    if !relays.servers.is_empty() {
        out.push(Block::Choice {
            label: "Try first".into(),
            options: vec![
                ("My host's relay".into(), relays.first == First::Host),
                ("My own servers".into(), relays.first == First::Own),
            ],
            command: "clpsi settings connections first host|own".into(),
        });
    }
    out.push(Block::Row(
        Row::switch(
            relays.relay_only,
            "Relay only",
            if relays.relay_only { "Your address is never shown to the other side. Where no relay answers, calls and direct connections are not made" } else { "Off: devices connect directly where they can, and each side then sees the other's address" },
        )
        .command(format!("clpsi settings connections relay-only {}", if relays.relay_only { "off" } else { "on" })),
    ));
    out.push(said(if now.synced {
        "Kept in your files, sealed with your passkey: the same wherever you sign in."
    } else {
        "Not in your files yet: they could not be written now. Your servers are never kept on a device, so until then they last only while clpsi runs."
    }));
    out.extend(outside_hosts(hooks));
    out
}

// ------------------------------------------------------------------ vault

fn span_of(seconds: u64) -> String {
    match seconds {
        s if s < 120 => format!("{s} seconds"),
        s if s < 3600 => format!("{} min", s / 60),
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

const IDLES: [u64; 4] = [300, 900, 3600, 28800];

/// What stands on the screen while the vault is unlocked: the vault's
/// own sentence for that state (claude/app-keys, APP-KEYS-DESIGN.md 3A,
/// "what the lock does not stop", A).
pub const WHILE_UNLOCKED: &str =
    "While unlocked, other programs you run can ask this vault to open sealed data.";

/// THE TERMINAL'S OWN SECTION. Nothing in it is in the account's settings
/// record: it is about this terminal's vault process, and is kept here.
pub fn vault(hooks: &dyn Hooks) -> Vec<Block> {
    let session = hooks.session();
    let vault = match hooks.vault() {
        Ok(vault) => vault,
        Err(fault) => return vec![failed(&fault, "Whether this terminal's vault is locked, how long it stays unlocked and the way to lock it will stand here.")],
    };
    let status = &vault.status;
    let who = session.account.clone().unwrap_or_default();
    let mut out = vec![head("This terminal")];
    out.push(Block::Facts(vec![
        ("Signed in".into(), format!("@{who} on {}", session.network)),
        (
            "Signing key".into(),
            vault
                .key
                .clone()
                .map_or("None in this terminal's vault".to_string(), |key| {
                    format!("\"{key}\", in this terminal's vault")
                }),
        ),
    ]));
    out.push(head("Lock"));
    if vault.gated && !status.has_password {
        out.push(Block::Row(
            Row::switch(false, "Locked, and it has no password yet", "It cannot be unlocked until it has one. The password is yours and typed here: clpsi never stores it, and nobody can bring it back for you")
                .end("Set a password", false)
                .command("clpsi settings vault password"),
        ));
    } else if status.locked {
        let row = Row::switch(
            false,
            "Locked",
            format!(
                "Nothing is signed and nothing sealed to you is read until it is unlocked.{}",
                if vault.gated {
                    " While it is locked it answers one thing only: a sign-in from your browser"
                } else {
                    " It is opened again when a key is next needed"
                }
            ),
        );
        out.push(Block::Row(if vault.gated {
            row.end("Unlock", false)
                .command("clpsi settings vault unlock")
        } else {
            row
        }));
    } else {
        out.push(Block::Row(
            Row::switch(
                true,
                "Unlocked",
                match status.seconds_left {
                    Some(left) => format!("It signs for you without asking again. It locks by itself in {}, if nothing uses it", span_of(left)),
                    None => format!("It signs for you without asking again. It locks by itself after {} without use", span_of(status.idle_seconds)),
                },
            )
            .end("Lock now", false)
            .command("clpsi settings vault lock"),
        ));
        out.push(Block::Said(WHILE_UNLOCKED.into(), Tone::Warn));
    }
    if status.wrong_tries > 0 {
        out.push(Block::Said(
            format!(
                "{} wrong {} since it was last unlocked.",
                status.wrong_tries,
                if status.wrong_tries == 1 {
                    "password"
                } else {
                    "passwords"
                }
            ),
            Tone::Warn,
        ));
    }
    if vault.gated && status.has_password {
        out.push(Block::Row(
            Row::new(
                Mark::Go,
                "Change the vault's password",
                "Asked for here, on clpsi's own question: never on the command line",
            )
            .command("clpsi settings vault password"),
        ));
    }
    out.push(head("Stay unlocked for"));
    let mut idles: Vec<u64> = IDLES.to_vec();
    if !idles.contains(&status.idle_seconds) {
        idles.push(status.idle_seconds);
        idles.sort_unstable();
    }
    out.push(Block::Choice {
        label: String::new(),
        options: idles
            .into_iter()
            .map(|s| (span_of(s), s == status.idle_seconds))
            .collect(),
        command: "clpsi settings vault idle <seconds>".into(),
    });
    out.push(said(match &vault.idle_from {
        Some(from) => format!("Counted from the last time a key was used. Now set by {from}, when the vault starts."),
        None => "Counted from the last time the vault did something for you. It is changed only while the vault is unlocked. Kept on this terminal only: it is not one of your account's settings.".to_string(),
    }));
    out.push(head("Sign out"));
    out.push(Block::Row(
        Row::new(Mark::Go, "Sign out of this terminal", "Forgets who is signed in here and locks the vault. Your account, its settings and your other devices are not changed")
            .end("Sign out", true)
            .command("clpsi settings vault sign-out"),
    ));
    out
}

// ---------------------------------------------------- activity, the pages

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Only {
    All,
    Failed,
    Refused,
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub app: Option<String>,
    pub only: Only,
    pub search: String,
}

impl Default for Filter {
    fn default() -> Self {
        Filter {
            app: None,
            only: Only::All,
            search: String::new(),
        }
    }
}

fn state(outcome: Outcome) -> (&'static str, Tone) {
    match outcome {
        Outcome::Applied => ("Applied", Tone::Good),
        Outcome::ChainRefused => ("Failed on chain", Tone::Bad),
        Outcome::RefusedPerson => ("You refused", Tone::Dim),
        Outcome::RefusedLocal => ("Stopped by clpsi", Tone::Warn),
        Outcome::Pushed => ("Sent, outcome not known yet", Tone::Dim),
        Outcome::Expired => ("Expired, never in a block", Tone::Warn),
    }
}
fn added(action: &ActionName) -> String {
    match (action.service.as_str(), action.method.as_str()) {
        ("keys", "publish") => "your account key".into(),
        ("vserver", "refill") => "a fuel refill".into(),
        (service, method) => format!("{service}.{method}"),
    }
}
/// How it got through: without a press (a standing permission), or by a press of the person's.
fn through(row: &ActivityRow) -> String {
    // (What was asked and refused was approved by nobody.)
    if row.outcome == Outcome::RefusedPerson {
        return "You were asked on a sheet".into();
    }
    match row.let_through {
        LetThrough::Budget => format!("No press: within @{}'s budget", row.app),
        LetThrough::Standing => "No press: a standing permission".into(),
        LetThrough::Own => "No press: clpsi's own".into(),
        LetThrough::AllowOnce => "You allowed it once".into(),
        LetThrough::FirstApproval => "You approved its first".into(),
        LetThrough::Sheet => "You approved it on a sheet".into(),
    }
}
fn kept_line(keeping: &Keeping) -> Block {
    said(format!(
        "{} For {} days or {} entries, whichever comes first.",
        if keeping.shared {
            "Shared between your devices — limits then count across all of them."
        } else {
            "Kept on this terminal."
        },
        keeping.days,
        thousands(keeping.entries as u64)
    ))
}

/// Whether a row is one the filter shows.
pub fn shows(filter: &Filter, row: &ActivityRow) -> bool {
    let state = match filter.only {
        Only::All => true,
        Only::Failed => matches!(row.outcome, Outcome::ChainRefused | Outcome::Expired),
        Only::Refused => matches!(row.outcome, Outcome::RefusedPerson | Outcome::RefusedLocal),
        Only::Open => row.outcome == Outcome::Pushed,
    };
    let typed = filter.search.trim().to_lowercase();
    state
        && (typed.is_empty()
            || row.app.contains(&typed)
            || row.via.contains(&typed)
            || row.tx_id.as_deref().is_some_and(|id| id.contains(&typed))
            || row
                .actions
                .iter()
                .any(|a| format!("{}.{}", a.service, a.method).contains(&typed)))
}

/// `clpsi activity`: the list, newest first, by day.
pub fn activity_page(hooks: &dyn Hooks, filter: &Filter) -> Vec<Block> {
    const WILL: &str = "Every transaction this terminal signs for you will be listed here, with the app that asked and the fuel it used. This terminal does not keep that list yet.";
    let gathered = (|| {
        let everything = hooks.activity(100, None)?;
        let rows = match &filter.app {
            Some(app) => hooks.activity(100, Some(app))?,
            None => everything.clone(),
        };
        Ok::<_, Fault>((
            everything,
            rows,
            hooks.activity_keeping()?,
            hooks.staged()?,
            hooks.spend_all()?,
            hooks.spends()?,
        ))
    })();
    let (everything, rows, keeping, waits, every, spends) = match gathered {
        Ok(all) => all,
        Err(fault) => return vec![failed(&fault, WILL)],
    };
    let me = hooks.session().account.unwrap_or_default();
    let mut out = Vec::new();
    let mine: Vec<&Staged> = waits
        .iter()
        .filter(|one| {
            one.state == StagedState::Open
                && !one.accepted.contains(&me)
                && !one.rejected.contains(&me)
        })
        .collect();
    if !mine.is_empty() {
        out.push(head("Waiting for you"));
        for one in mine {
            out.push(Block::Row(
                Row::new(
                    Mark::Go,
                    format!("@{} proposes a transaction", one.proposer),
                    format!(
                        "{}\n{} of the {} whose answer counts have accepted. It waits for yours.",
                        one.actions
                            .iter()
                            .map(|(a, _)| format!("{}.{}", a.service, a.method))
                            .collect::<Vec<_>>()
                            .join(", "),
                        one.accepted.len(),
                        one.needed.len()
                    ),
                )
                .command(format!("clpsi activity staged {}", one.id)),
            ));
        }
    }
    // THE TOTALS are what each app has spent of its budget (the same count the limits use), not a sum over this
    // list: clearing the list does not change them.
    let mut per_app: Vec<&Spend> = spends
        .iter()
        .filter(|spend| {
            spend
                .spent
                .as_deref()
                .is_some_and(|spent| number(spent) > 0.0)
        })
        .collect();
    per_app.sort_by(|a, b| {
        number(b.spent.as_deref().unwrap_or("0"))
            .total_cmp(&number(a.spent.as_deref().unwrap_or("0")))
    });
    if !per_app.is_empty() {
        out.push(head("Fuel used this period, all apps"));
        out.push(said(format!(
            "{} PSI of the {} PSI your apps may use together",
            every.spent.clone().unwrap_or_default(),
            every.budget
        )));
        for spend in &per_app {
            let spent = spend.spent.as_deref().unwrap_or("0");
            match spend
                .limit
                .as_ref()
                .filter(|limit| !limit.ask && number(&limit.budget) > 0.0)
            {
                Some(limit) => {
                    let part = number(spent) / number(&limit.budget);
                    out.push(Block::Meter {
                        label: format!("@{}", spend.app),
                        words: format!("{spent} of {} PSI", limit.budget),
                        part,
                        reached: part >= 1.0,
                    });
                }
                None => out.push(Block::Facts(vec![(
                    format!("@{}", spend.app),
                    format!("{spent} PSI"),
                )])),
            }
        }
        out.push(command("clpsi settings limits"));
    }
    if everything.is_empty() {
        out.push(Block::Empty(if per_app.is_empty() {
            "Nothing signed on this terminal yet. Every transaction an app sends for you through clpsi is listed here, with what it used.".into()
        } else {
            "Nothing is in the list: it was cleared, or everything in it is past its keeping. What each app has spent of its budget is as it was.".into()
        }));
        out.push(kept_line(&keeping));
        return out;
    }
    let shown: Vec<&ActivityRow> = rows.iter().filter(|row| shows(filter, row)).collect();
    let mut apps: Vec<&str> = everything.iter().map(|row| row.app.as_str()).collect();
    apps.sort_unstable();
    apps.dedup();
    out.push(head("Show"));
    out.push(Block::Choice {
        label: "App".into(),
        options: std::iter::once(("All apps".to_string(), filter.app.is_none()))
            .chain(
                apps.iter()
                    .map(|app| (format!("@{app}"), filter.app.as_deref() == Some(*app))),
            )
            .collect(),
        command: String::new(),
    });
    out.push(Block::Choice {
        label: "State".into(),
        options: [(Only::All, "All"), (Only::Failed, "Failed"), (Only::Refused, "Refused"), (Only::Open, "Not settled")].iter().map(|(only, name)| (name.to_string(), filter.only == *only)).collect(),
        command: "clpsi activity [--app <app>] [--state failed|refused|open] [--search <an app, a service or an action>]".into(),
    });
    if shown.is_empty() {
        out.push(Block::Empty("Nothing in the log matches.".into()));
    }
    let mut days: Vec<String> = Vec::new();
    for row in &shown {
        let day = day_of(hooks, row.at_ms);
        if !days.contains(&day) {
            days.push(day);
        }
    }
    for day in days {
        let of: Vec<&&ActivityRow> = shown
            .iter()
            .filter(|row| day_of(hooks, row.at_ms) == day)
            .collect();
        let sum: f64 = of
            .iter()
            .map(|row| number(row.used.as_deref().unwrap_or("0")))
            .sum();
        out.push(head(format!("{day} · {sum:.4} PSI")));
        for row in of {
            let (words, tone) = state(row.outcome);
            let first = row
                .actions
                .first()
                .map_or(String::new(), |a| format!("{}.{}", a.service, a.method));
            let more = if row.actions.len() > 1 {
                format!(" and {} more", row.actions.len() - 1)
            } else {
                String::new()
            };
            let via = if row.via != row.app {
                format!(", through @{}", row.via)
            } else {
                String::new()
            };
            let mut small = format!("{words} · {}", through(row));
            for a in &row.appended {
                small.push_str(&format!(" · clpsi added: {}", added(a)));
            }
            match row.outcome {
                Outcome::ChainRefused => small.push_str(
                    &row.refusal
                        .as_ref()
                        .map_or(String::new(), |text| format!("\nThe chain: {text}")),
                ),
                Outcome::RefusedLocal => small.push_str(
                    &row.why
                        .as_ref()
                        .map_or(String::new(), |words| format!("\n{words}")),
                ),
                _ => {}
            }
            out.push(Block::Row(
                Row::new(
                    Mark::Go,
                    format!(
                        "{}  @{}{via}  {first}{more}",
                        clock(hooks, row.at_ms),
                        row.app
                    ),
                    small,
                )
                .small_tone(tone)
                .end(
                    row.used
                        .as_ref()
                        .map_or("—".to_string(), |used| format!("{used} PSI")),
                    false,
                )
                .command(format!("clpsi activity {}", row.id)),
            ));
        }
    }
    out.push(kept_line(&keeping));
    out
}

fn action_shown(n: usize, a: &ActionRecord, added: bool) -> Vec<Block> {
    let name = &a.name;
    let mut out = vec![Block::Row(Row::new(
        Mark::Item,
        format!(
            "{n}. {}.{}{}",
            name.service,
            name.method,
            if added { "  (added by clpsi)" } else { "" }
        ),
        format!("Sent by @{} to @{}", name.sender, name.service),
    ))];
    match &a.args {
        Some(args) => {
            out.push(Block::Mono(args.clone()));
            out.push(Block::Under("Shown with the current schema.".into()));
        }
        None => out.push(Block::Under(format!("Arguments: {} bytes. The schema gives no readable form, or they were too large to keep.", thousands(a.args_len)))),
    }
    let plugin = short(&a.plugin_plain);
    let by = &a.described_by;
    match a.described {
        // THE SERVICE'S OWN WORDS, and marked as such: under a line of clpsi's that says whose they are, each
        // behind a bar. They are the text of the one description that is kept (`said.rs`); where that cannot be
        // read as text, none of it is shown.
        Described::Described => {
            let when = if a.shown_before { "you saw this before approving" } else { "described after signing" };
            match a.said.as_deref().map(super::said::text) {
                Some(Ok(lines)) if !lines.is_empty() => {
                    out.push(Block::Under(format!("Described by @{by} ({plugin}; {when}):")));
                    out.extend(lines.into_iter().map(Block::Quoted));
                }
                Some(Ok(_)) => out.push(Block::Under(format!("Described by @{by} ({plugin}; {when}), with no words."))),
                Some(Err(why)) => out.push(Block::Under(format!("Described by @{by} ({plugin}; {when}). Its words are not shown here: {why}. Read it in Home, under Activity."))),
                None => out.push(Block::Under(format!("Described by @{by} ({plugin}; {when}). Read it in Home, under Activity."))),
            }
        }
        Described::None => out.push(Block::Under(format!("@{by} does not describe this action."))),
        Described::Pending => out.push(Block::Under(format!("@{by} has not described this action yet. The plugin that was loaded when you signed ({plugin}) is asked once, when clpsi is idle or when you look."))),
        Described::Gone => out.push(Block::Under(format!("Not described: the version of @{by}'s plugin that was loaded when you signed ({plugin}) is no longer to be had."))),
    }
    out
}

/// `clpsi activity <id>`: one entry whole.
pub fn entry_page(hooks: &dyn Hooks, id: &str) -> Vec<Block> {
    const WILL: &str = "This terminal does not keep the list of what it signed yet.";
    let (entry, keeping) = match (hooks.activity_entry(id), hooks.activity_keeping()) {
        (Ok(entry), Ok(keeping)) => (entry, keeping),
        (Err(fault), _) | (_, Err(fault)) => return vec![failed(&fault, WILL)],
    };
    let Some(entry) = entry else {
        return vec![Block::Empty("This entry is not kept any more.".into())];
    };
    let one = &entry.head;
    let (words, tone) = state(one.outcome);
    let via = if one.via != one.app {
        format!(", through @{}", one.via)
    } else {
        String::new()
    };
    let mut out = vec![
        head(format!("@{}{via}", one.app)),
        said(whole(hooks, one.at_ms)),
        Block::Said(words.to_string(), tone),
    ];
    if let Some(text) = &one.refusal {
        out.push(head("The chain refused it, in its words"));
        out.push(Block::Mono(text.clone()));
    }
    if let (Outcome::RefusedLocal, Some(words)) = (one.outcome, &one.why) {
        out.push(head("clpsi did not send it"));
        out.push(said(words.clone()));
    }
    out.push(head("From clpsi"));
    let dash = || "—".to_string();
    let mut how = through(one);
    if let (Some(words), true) = (&one.why, one.outcome != Outcome::RefusedLocal) {
        how.push_str(&format!(". {words}"));
    }
    let mut facts = vec![
        ("Sender".to_string(), format!("@{}", one.account)),
        ("Fee payer".to_string(), format!("@{}", one.payer)),
        (
            "Fuel used".to_string(),
            one.used
                .as_ref()
                .map_or_else(dash, |used| format!("{used} PSI")),
        ),
        (
            "Estimated before".to_string(),
            one.estimate
                .as_ref()
                .map_or_else(dash, |estimate| format!("{estimate} PSI")),
        ),
        (
            "CPU charged".to_string(),
            one.cpu_us
                .map_or_else(dash, |us| format!("{} µs", thousands(us))),
        ),
        ("Time".to_string(), whole(hooks, one.at_ms)),
        ("Signed on".to_string(), one.device.clone()),
        ("Let through".to_string(), how),
    ];
    if let Some(tx) = &one.tx_id {
        facts.push(("Transaction".to_string(), tx.clone()));
    }
    facts.push((
        "Block".to_string(),
        match (one.block, one.outcome) {
            (Some(block), _) => format!(
                "Included in block {}{}{}",
                thousands(block),
                entry
                    .block_id
                    .as_ref()
                    .map_or(String::new(), |id| format!(" (id {})", short(id))),
                if entry.proof { " · proof kept" } else { "" }
            ),
            (None, Outcome::Pushed) => {
                "Not known yet. clpsi asks the network again when it next runs.".to_string()
            }
            (None, Outcome::Expired) => format!(
                "Never in a block. It expired at {}.",
                clock(hooks, one.expires_s * 1000)
            ),
            // (The web says "Not sent" of this one too; a transaction the chain refused was sent.)
            (None, Outcome::ChainRefused) => "In no block: the chain refused it.".to_string(),
            (None, _) => "Not sent, so in no block.".to_string(),
        },
    ));
    out.push(Block::Facts(facts));
    out.push(head(if entry.actions.len() > 1 {
        format!("{} actions, in order", entry.actions.len())
    } else {
        "The action".to_string()
    }));
    for (n, a) in entry.actions.iter().enumerate() {
        out.extend(action_shown(n + 1, a, false));
    }
    if !entry.appended.is_empty() {
        out.push(head("Added by clpsi"));
        for (n, a) in entry.appended.iter().enumerate() {
            out.extend(action_shown(entry.actions.len() + n + 1, a, true));
        }
    }
    out.push(kept_line(&keeping));
    out
}

/// `clpsi activity staged <id>`: a staged transaction that names the person among those whose answer counts.
pub fn staged_page(hooks: &dyn Hooks, id: u32) -> Vec<Block> {
    let staged = match hooks.staged_one(id) {
        Ok(Some(staged)) => staged,
        Ok(None) => return vec![Block::Empty("This proposal is no longer staged: it was executed, rejected, or removed by its proposer.".into())],
        Err(fault) => return vec![failed(&fault, "Proposals that wait for your answer will be shown here. clpsi cannot read them yet.")],
    };
    let me = hooks.session().account.unwrap_or_default();
    let mine = if staged.accepted.contains(&me) {
        Some(true)
    } else if staged.rejected.contains(&me) {
        Some(false)
    } else {
        None
    };
    let (words, tone) = match (staged.state, staged.enough, mine) {
        (StagedState::Executed, _, _) => ("Executed".to_string(), Tone::Good),
        (StagedState::Rejected, _, _) => ("Rejected, and removed".to_string(), Tone::Bad),
        (_, true, _) => (
            "Enough have accepted. It waits to be executed".to_string(),
            Tone::Dim,
        ),
        (_, _, Some(accepted)) => (
            format!(
                "You {}. It waits for the others",
                if accepted { "accepted" } else { "rejected" }
            ),
            Tone::Dim,
        ),
        _ => ("It waits for your answer".to_string(), Tone::Warn),
    };
    let mut out = vec![
        head(format!("@{} proposes a transaction", staged.proposer)),
        said(format!(
            "Staged {}, in block {}",
            whole(hooks, staged.propose_date_ms),
            thousands(staged.propose_block)
        )),
        Block::Said(words, tone),
        head(format!(
            "Whose acceptance can count: {} of {} have accepted{}",
            staged.accepted.len(),
            staged.needed.len(),
            if staged.enough {
                ", which is enough"
            } else {
                ", not enough yet"
            }
        )),
    ];
    for account in &staged.needed {
        let (answer, tone) = if staged.accepted.contains(account) {
            ("Accepted", Tone::Good)
        } else if staged.rejected.contains(account) {
            ("Rejected", Tone::Bad)
        } else {
            ("No answer yet", Tone::Dim)
        };
        let mut row = Row::new(
            Mark::Item,
            format!("@{account}{}", if *account == me { " (you)" } else { "" }),
            if *account == staged.proposer {
                "Proposed it: a proposal is also an acceptance"
            } else {
                ""
            },
        )
        .end(answer, tone == Tone::Bad);
        row.small_tone = Tone::Dim;
        out.push(Block::Row(row));
    }
    let mut senders: Vec<String> = staged
        .actions
        .iter()
        .map(|(a, _)| format!("@{}", a.sender))
        .collect();
    senders.dedup();
    out.push(head("From clpsi"));
    out.push(Block::Facts(vec![
        ("Proposer".into(), format!("@{}", staged.proposer)),
        ("Senders of its actions".into(), senders.join(", ")),
        ("Staged transaction".into(), format!("#{} · {}", staged.id, short(&staged.txid))),
        ("When enough accept".into(), if staged.auto_exec { "It executes by itself" } else { "Somebody must execute it" }.into()),
        ("Fuel".into(), "Your answer is one transaction of yours. The staged actions use fuel when they execute.".into()),
        ("Block".into(), if staged.state == StagedState::Executed { "Executed. Its block is in the history of the staging service." } else { "Not executed, so in no block" }.into()),
    ]));
    out.push(head(if staged.actions.len() > 1 {
        format!(
            "{} actions, frozen as proposed, in order",
            staged.actions.len()
        )
    } else {
        "The action, frozen as proposed".to_string()
    }));
    for (n, (a, args)) in staged.actions.iter().enumerate() {
        out.push(Block::Row(Row::new(
            Mark::Item,
            format!("{}. {}.{}", n + 1, a.service, a.method),
            format!("Sent by @{} to @{}", a.sender, a.service),
        )));
        match args {
            Some(args) => out.push(Block::Mono(args.clone())),
            None => out.push(Block::Under(
                "The schema gives no readable arguments for it.".into(),
            )),
        }
    }
    out.push(said("What each service says of its action is a page, which a terminal does not draw: read it in Home before you answer, because you are approving what somebody else wrote."));
    if staged.state == StagedState::Open && !staged.enough {
        match mine {
            None => {
                out.push(command(format!(
                    "clpsi activity staged {} accept",
                    staged.id
                )));
                out.push(command(format!(
                    "clpsi activity staged {} reject",
                    staged.id
                )));
            }
            Some(accepted) => {
                out.push(said(format!(
                    "You {} it. You can change your answer while it is staged.",
                    if accepted { "accepted" } else { "rejected" }
                )));
                out.push(command(format!(
                    "clpsi activity staged {} {}",
                    staged.id,
                    if accepted { "reject" } else { "accept" }
                )));
            }
        }
    }
    out
}
