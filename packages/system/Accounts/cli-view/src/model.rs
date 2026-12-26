//! THE ACCOUNTS VIEW WITHOUT A TERMINAL: what is shown, as lines of text,
//! and what each key does. It is the page's pattern
//! (packages/system/Accounts/ui/src/page.ts), step for step and word for
//! word; only the rendering differs.
//!
//! THE HOOKS CONTRACT is the page's (ui/src/hooks.ts), here as data.
//! WHAT IS SHOWN comes as the answers of the view's live queries on its own
//! app's plugin ([`Model::requests_item`], [`Model::trusted_item`]: each is
//! handed every answer, now and whenever what it selects changes); the
//! model reads nothing and asks for nothing to be read again. WHAT THE
//! PERSON DOES is an [`Ask`], and what became of it a [`Heard`]. The live
//! answerer is the accounts client plugin (lib.rs); the tests' is the
//! plugin's own schema over decisions in memory (tests/screen.rs).

use crate::queries::{requests, trusted};
use accounts_client_api::{Asking, Chosen, TrustedApp};
use psibase_client_plugin::live::Live;

/// Said while an answer says changes made elsewhere do not arrive by themselves.
pub const NOT_FOLLOWED: &str =
    "Not updating by itself right now. It refreshes when you open this view or make a change.";
/// The plugin was replaced by one with another schema while the view was open.
pub const UPDATED: &str = "Accounts was updated: open it again.";

/// THE TABS THERE ARE. The page's design has three (Profile, Security,
/// Services: ui/SPEC.md lists every item and what it needs). A view shows
/// only what its hooks can say, and a tab they can say nothing of is not
/// among the tabs: the accounts plugin answers the account's name and the
/// replacing of its service's program today, so these two. Security (the
/// Owner and the Manager of the account, each with its auth service's own
/// terminal view under it) comes here when the plugin and the terminal's
/// host have what it needs, in the page's words. Replacing the program from
/// a file moves to the App Store in the design (`services.replace`); it
/// stays here until the App Store has it.
pub const TABS: [&str; 2] = ["Profile", "Services"];
pub const PROGRAM: usize = 1;

/// What a refusal says of what a program is made of stays inside Details
/// (the page's `refusalWords`): the plain words, and the check's own where
/// they are not for a person to read.
pub const NOT_A_PROGRAM: &str = "This file is not a program an account can run.";
pub fn refusal_words(problem: &str) -> (&str, Option<&str>) {
    let lower = problem.to_lowercase();
    let inside = [
        "webassembly",
        "wasm",
        "module",
        "component",
        "magic",
        "header",
        "hash",
        "sha256",
        "sha-256",
    ]
    .iter()
    .any(|word| lower.contains(word));
    match inside {
        true => (NOT_A_PROGRAM, Some(problem)),
        false => (problem, None),
    }
}

/// The same for what came back when the file was sent (the page's
/// `failureWords`): said after "Not replaced: ", the network's own words
/// behind the details key.
pub const NOT_RUNNABLE: &str = "this file is not a program this network can run.";
pub fn failure_words(reason: &str) -> (&str, Option<&str>) {
    match refusal_words(reason) {
        (_, Some(inside)) => (NOT_RUNNABLE, Some(inside)),
        plain => plain,
    }
}

/// Whether the account runs a program; `Unknown`: it cannot be said, and
/// the view then says nothing of it. `since`: seconds, where known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ProgramState {
    #[default]
    Unknown,
    None,
    Runs {
        since: Option<u64>,
    },
}

/// Where the replacing of the program is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    Choosing,
    Refused(Chosen),
    Confirm(Chosen),
    Sending(Chosen),
    Failed(Chosen, String),
}

/// What the view asks its plugin to DO. (Nothing here reads.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    ChooseProgram,
    ReplaceProgram {
        account: String,
        chosen: Chosen,
    },
    AnswerRequest {
        id: String,
        allow: bool,
        always: bool,
    },
    Distrust {
        account: String,
        app: String,
    },
    /// The person leaves the view.
    Leave,
}

/// What became of an [`Ask`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Chosen(Option<Chosen>),
    /// The program was replaced, or why not.
    Replaced(Result<(), String>),
    Answered(Result<(), String>),
    Distrusted(Result<(), String>),
    /// A chooser that failed, in words.
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Model {
    /// The signed-in account; empty: nobody.
    pub user: String,
    pub network: String,
    pub tab: usize,
    pub program: ProgramState,
    pub step: Step,
    /// What is being sent is the account's first program (said when it was
    /// sent: what the account runs may be said anew before the answer).
    pub adding: bool,
    /// The requests that wait, as the live query last answered.
    pub requests: Vec<Asking>,
    /// Whether that query has answered at all.
    pub requests_known: bool,
    /// An answer said changes made elsewhere do not arrive by themselves.
    pub not_followed: bool,
    /// The request the client asked to be shown first; empty: the oldest.
    pub front: String,
    /// "Always trust <app> for this", ticked.
    pub always: bool,
    pub answering: bool,
    pub trusted: Vec<TrustedApp>,
    pub selected: usize,
    pub details: bool,
    pub message: String,
    pub failed: bool,
}

/// Days since 1970 as a date.
pub fn when(seconds: u64) -> String {
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// A size for a person: "512 bytes", "47.1 KB", "2.4 MB".
pub fn size_words(bytes: u64) -> String {
    match bytes {
        1 => "1 byte".to_string(),
        b if b < 1024 => format!("{b} bytes"),
        b if b < 1024 * 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{:.1} MB", b as f64 / 1024.0 / 1024.0),
    }
}

/// A fingerprint as it is compared: in fours.
pub fn fingerprint_words(hex: &str) -> String {
    hex.as_bytes()
        .chunks(4)
        .map(|four| String::from_utf8_lossy(four).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

impl Model {
    /// The request that is shown: the presented one, or the oldest.
    pub fn request(&self) -> Option<&Asking> {
        self.requests
            .iter()
            .find(|r| r.id == self.front)
            .or(self.requests.first())
    }

    /// AN ANSWER OF THE LIVE QUERY of the requests that wait: now, and
    /// whenever one comes or is decided.
    pub fn requests_item(&mut self, item: Result<Live, String>) {
        let read = item.and_then(|live| match requests::read(&live.answer) {
            Ok(requests::Answer::Data {
                data:
                    Some(requests::Data {
                        requests: Some(rows),
                    }),
                ..
            }) => Ok((live.followed, rows)),
            Ok(requests::Answer::Data { errors, .. }) => Err(errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_default()),
            Ok(requests::Answer::Refused(why)) => Err(why),
            Ok(requests::Answer::OtherDefinitions) => Err(UPDATED.to_string()),
            Err(why) => Err(why.to_string()),
        });
        match read {
            Ok((followed, rows)) => {
                self.not_followed = !followed;
                self.requests_known = true;
                self.requests = rows
                    .into_iter()
                    .map(|row| Asking {
                        id: row.id,
                        app: row.app,
                        account: row.account,
                        code_hash: row.code_hash,
                        size: row.size,
                        question: row.question,
                        always: row.always,
                        asked_at: row.asked_at,
                    })
                    .collect();
                self.fronted();
            }
            Err(why) => self.say(Err(why)),
        }
    }

    /// AN ANSWER OF THE LIVE QUERY of the apps that are always trusted.
    pub fn trusted_item(&mut self, item: Result<Live, String>) {
        let read = item.and_then(|live| match trusted::read(&live.answer) {
            Ok(trusted::Answer::Data {
                data:
                    Some(trusted::Data {
                        trusted: Some(rows),
                    }),
                ..
            }) => Ok((live.followed, rows)),
            Ok(trusted::Answer::Data { errors, .. }) => Err(errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_default()),
            Ok(trusted::Answer::Refused(why)) => Err(why),
            Ok(trusted::Answer::OtherDefinitions) => Err(UPDATED.to_string()),
            Err(why) => Err(why.to_string()),
        });
        match read {
            Ok((followed, rows)) => {
                self.not_followed = !followed;
                self.trusted = rows
                    .into_iter()
                    .map(|row| TrustedApp {
                        account: row.account,
                        app: row.app,
                        since: row.since,
                    })
                    .collect();
                self.selected = self.selected.min(self.trusted.len().saturating_sub(1));
            }
            Err(why) => self.say(Err(why)),
        }
    }

    /// Whether the account runs a program, as whatever can say it says it
    /// (nothing can today: lib.rs).
    pub fn program_is(&mut self, program: ProgramState) {
        self.program = program;
    }

    /// The request the view was presented for is not among those that
    /// wait: it was decided already.
    fn fronted(&mut self) {
        if self.front.is_empty() || !self.requests_known {
            return;
        }
        if !self.requests.iter().any(|r| r.id == self.front) {
            self.front.clear();
            if !self.answering {
                self.say(Ok("That request was decided already.".to_string()));
            }
        }
    }

    /// The account is known to run no program: it is given its first, not a replacement.
    pub fn first(&self) -> bool {
        self.program == ProgramState::None
    }

    fn say(&mut self, result: Result<String, String>) {
        (self.message, self.failed) = match result {
            Ok(text) => (text, false),
            Err(text) => (text, true),
        };
    }

    /// The keys that do something now, for the client's hint line.
    pub fn hint(&self) -> &'static str {
        if self.user.is_empty() {
            return "Esc leave";
        }
        if self.request().is_some() {
            return "a allow   d don't allow   t always trust this app   i details";
        }
        if self.tab != PROGRAM {
            return "←→ a tab   Esc leave";
        }
        match self.step {
            Step::Idle if self.first() => {
                "Enter add a program   ↑↓ a trusted app   x remove it   ←→ a tab   Esc leave"
            }
            Step::Idle => {
                "Enter replace program   ↑↓ a trusted app   x remove it   ←→ a tab   Esc leave"
            }
            Step::Choosing | Step::Sending(_) => "",
            Step::Refused(_) => "Enter choose another file   i details   Esc cancel",
            Step::Confirm(_) if self.first() => "Enter add program   i details   Esc cancel",
            Step::Confirm(_) => "Enter replace program   i details   Esc cancel",
            Step::Failed(..) => "Enter try again   i details   Esc cancel",
        }
    }

    /// A key, pressed: what changes, and what is asked of the hooks.
    pub fn press(&mut self, key: &str) -> Vec<Ask> {
        if self.user.is_empty() {
            return match key {
                "Esc" | "q" => vec![Ask::Leave],
                _ => Vec::new(),
            };
        }
        if let Some(request) = self.request().cloned() {
            if self.answering {
                return Vec::new();
            }
            let allow = match key {
                "a" => true,
                "d" => false,
                "t" => {
                    self.always = !self.always;
                    return Vec::new();
                }
                "i" => {
                    self.details = !self.details;
                    return Vec::new();
                }
                _ => return Vec::new(),
            };
            self.answering = true;
            self.say(Ok(String::new()));
            // "Always" is a way of allowing: a refusal is never kept as a trust.
            return vec![Ask::AnswerRequest {
                id: request.id,
                allow,
                always: allow && self.always,
            }];
        }
        match key {
            "Left" | "BackTab" if self.resting() => {
                self.tab = (self.tab + TABS.len() - 1) % TABS.len()
            }
            "Right" | "Tab" if self.resting() => self.tab = (self.tab + 1) % TABS.len(),
            "1" | "2" if self.resting() => self.tab = key.parse::<usize>().unwrap() - 1,
            "q" if self.resting() => return vec![Ask::Leave],
            "Esc" if self.resting() => return vec![Ask::Leave],
            _ if self.tab != PROGRAM => {}
            "i" => self.details = !self.details,
            "Esc" => {
                if matches!(
                    self.step,
                    Step::Refused(_) | Step::Confirm(_) | Step::Failed(..)
                ) {
                    self.step = Step::Idle;
                    self.details = false;
                    self.say(Ok(String::new()));
                }
            }
            "Enter" => match self.step.clone() {
                Step::Idle | Step::Refused(_) => {
                    self.step = Step::Choosing;
                    self.say(Ok(String::new()));
                    return vec![Ask::ChooseProgram];
                }
                // Only a file that passed the check is ever sent.
                Step::Confirm(chosen) | Step::Failed(chosen, _) if chosen.problem.is_empty() => {
                    self.step = Step::Sending(chosen.clone());
                    self.adding = self.first();
                    return vec![Ask::ReplaceProgram {
                        account: self.user.clone(),
                        chosen,
                    }];
                }
                _ => {}
            },
            "Up" | "k" if self.step == Step::Idle => {
                self.selected = self.selected.saturating_sub(1)
            }
            "Down" | "j" if self.step == Step::Idle => {
                self.selected = (self.selected + 1).min(self.trusted.len().saturating_sub(1))
            }
            "x" if self.step == Step::Idle => {
                if let Some(row) = self.trusted.get(self.selected) {
                    return vec![Ask::Distrust {
                        account: row.account.clone(),
                        app: row.app.clone(),
                    }];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// Nothing is half done: the tabs can be changed and the view left.
    fn resting(&self) -> bool {
        self.tab != PROGRAM || self.step == Step::Idle
    }

    /// The client presented the view for a request: what it is, is in the
    /// live answer of the requests that wait.
    pub fn present(&mut self, request: &str) {
        self.front = request.to_string();
        self.fronted();
    }

    /// What became of an ask. Nothing is read because of it: the live
    /// queries say what changed.
    pub fn heard(&mut self, heard: Heard) {
        match heard {
            Heard::Chosen(chosen) => {
                self.step = match chosen {
                    // Nothing chosen: where the person was.
                    None => Step::Idle,
                    Some(chosen) if chosen.problem.is_empty() => Step::Confirm(chosen),
                    Some(chosen) => Step::Refused(chosen),
                }
            }
            Heard::Replaced(result) => {
                let Step::Sending(chosen) = self.step.clone() else {
                    return;
                };
                match result {
                    Ok(()) => {
                        self.step = Step::Idle;
                        self.details = false;
                        self.say(Ok(match self.adding {
                            true => "The program was added.",
                            false => "The program was replaced.",
                        }
                        .to_string()));
                    }
                    Err(why) => self.step = Step::Failed(chosen, why),
                }
            }
            Heard::Answered(result) => {
                self.answering = false;
                match result {
                    Ok(()) => {
                        self.always = false;
                        self.details = false;
                        self.front.clear();
                    }
                    Err(why) => self.say(Err(why)),
                }
            }
            Heard::Distrusted(result) => {
                if let Err(why) = result {
                    self.say(Err(why));
                }
            }
            Heard::Failed(why) => {
                if self.step == Step::Choosing {
                    self.step = Step::Idle;
                }
                self.say(Err(why));
            }
        }
    }

    /// Another account signed in: nothing shown, chosen or half answered is this one's.
    pub fn signed_in(&mut self, user: &str) {
        *self = Model {
            user: user.to_string(),
            network: std::mem::take(&mut self.network),
            tab: self.tab,
            ..Model::default()
        };
    }
}

/// The rows of a Details block, a name and its value: every value starts in
/// one column, three spaces after the longest name of the block.
fn rows(facts: &[(&str, String)]) -> Vec<String> {
    let width = facts
        .iter()
        .map(|(name, _)| name.chars().count())
        .max()
        .unwrap_or(0);
    facts
        .iter()
        .map(|(name, value)| format!("    {name:<width$}   {value}"))
        .collect()
}

/// What is known of a file the person chose. Its size is of the bytes the
/// plugin read: of a file longer than any program that is one byte past the
/// most, and the rest was not read. Its hash is the CHAIN'S: of the code the
/// file is sent as, under the name a request's hash has, so that the person
/// compares it with what the chain holds afterwards.
fn facts(chosen: &Chosen) -> Vec<(&'static str, String)> {
    let most = accounts_client_api::MAX_CODE as u64;
    let mut facts = vec![
        ("File", chosen.name.clone()),
        (
            "Size",
            match chosen.size > most {
                true => format!("more than {} ({most} bytes)", size_words(most)),
                false => format!("{} ({} bytes)", size_words(chosen.size), chosen.size),
            },
        ),
    ];
    if !chosen.code_hash.is_empty() {
        facts.push((
            "Code hash (SHA-256 of the stored code)",
            fingerprint_words(&chosen.code_hash),
        ));
    }
    facts
}

fn details(model: &Model, facts: &[(&str, String)]) -> Vec<String> {
    match model.details {
        true => [vec!["  ▾ Details (i)".to_string()], rows(facts)].concat(),
        false => vec!["  ▸ Details (i)".to_string()],
    }
}

/// The screen, as text.
pub fn lines(model: &Model) -> Vec<String> {
    let path = [model.network.as_str(), "Accounts", model.user.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
    let mut lines = vec![path, String::new()];
    if model.user.is_empty() {
        lines.push("Sign in to see your account.".to_string());
        return lines;
    }
    if let Some(request) = model.request() {
        // A request waits: it is the one thing on the screen until it is answered.
        lines.push(request.question.clone());
        if model.requests.len() > 1 {
            let more = model.requests.len() - 1;
            lines.push(format!(
                "{more} more {} after this one.",
                if more == 1 {
                    "request waits"
                } else {
                    "requests wait"
                }
            ));
        }
        lines.push(String::new());
        lines.push(format!(
            "  [{}] {}   (t)",
            if model.always { "x" } else { " " },
            request.always
        ));
        lines.push(String::new());
        lines.push("  a   Allow".to_string());
        lines.push("  d   Don't allow".to_string());
        lines.push(String::new());
        // The hash of a request is the chain's: of the code as it is stored, not of a file. Its size is what
        // the app STATED for the code and nobody checked: it is named so, and nothing here calls the code a program.
        lines.extend(details(
            model,
            &[
                ("Asked", when(request.asked_at)),
                (
                    "Size stated for the code",
                    format!(
                        "{} ({} bytes)",
                        size_words(request.size as u64),
                        request.size
                    ),
                ),
                (
                    "Code hash (SHA-256 of the stored code)",
                    fingerprint_words(&request.code_hash),
                ),
            ],
        ));
        if !model.message.is_empty() {
            lines.push(String::new());
            lines.push(format!("  {}", model.message));
        }
        return lines;
    }
    lines.push(
        TABS.iter()
            .enumerate()
            .map(|(at, name)| match at == model.tab {
                true => format!("[{name}]"),
                false => format!(" {name} "),
            })
            .collect::<Vec<_>>()
            .join(" "),
    );
    lines.push(String::new());
    let user = &model.user;
    let first = model.first();
    match model.tab {
        0 => {
            lines.push(format!("  @{user}"));
            // (The page's own word for it: ui/src/page.ts `ACCESS_WORDS`, `self`.)
            lines.push("  Signed in".to_string());
        }
        _ => {
            match &model.step {
                Step::Idle | Step::Choosing => {
                    match &model.program {
                        ProgramState::Unknown => {}
                        ProgramState::None => lines.push(format!("  @{user} runs no service.")),
                        ProgramState::Runs { since: None } => {
                            lines.push(format!("  @{user} runs a service."))
                        }
                        ProgramState::Runs { since: Some(since) } => {
                            lines.push(format!("  @{user} runs a service, since {}.", when(*since)))
                        }
                    }
                    lines.push("  A service makes an account an app: it answers when the account is called.".to_string());
                    lines.push(match first {
                        true => "  Adding its program takes effect at once.".to_string(),
                        false => "  Replacing its program takes effect at once.".to_string(),
                    });
                    lines.push(String::new());
                    lines.push(match model.step {
                        Step::Choosing => "  Choosing…".to_string(),
                        _ if first => "  Enter   Add a program".to_string(),
                        _ => "  Enter   Replace program".to_string(),
                    });
                }
                Step::Refused(chosen) => {
                    let (words, inside) = refusal_words(&chosen.problem);
                    lines.push(format!("  {}", chosen.name));
                    lines.push(format!("  {words}"));
                    lines.push(String::new());
                    lines.push("  Enter   Choose another file".to_string());
                    lines.push("  Esc     Cancel".to_string());
                    let mut facts = facts(chosen);
                    if let Some(inside) = inside {
                        facts.push(("What the check said", inside.to_string()));
                    }
                    lines.extend(details(model, &facts));
                }
                Step::Confirm(chosen) | Step::Sending(chosen) | Step::Failed(chosen, _) => {
                    lines.push(match first {
                        true => format!("  Add {} as the program of @{user}?", chosen.name),
                        false => format!("  Replace the program of @{user} with {}?", chosen.name),
                    });
                    lines.push(match &model.step {
                        Step::Failed(_, why) if first => {
                            format!("  Not added: {}", failure_words(why).0)
                        }
                        Step::Failed(_, why) => format!("  Not replaced: {}", failure_words(why).0),
                        _ if first => "  The file was checked on this device and is a program.".to_string(),
                        _ => "  The file was checked on this device and is a program. The one that runs now stops being used.".to_string(),
                    });
                    lines.push(String::new());
                    lines.push(match model.step {
                        Step::Sending(_) if first => "  Adding…".to_string(),
                        Step::Sending(_) => "  Replacing…".to_string(),
                        Step::Failed(..) => "  Enter   Try again".to_string(),
                        _ if first => "  Enter   Add program".to_string(),
                        _ => "  Enter   Replace program".to_string(),
                    });
                    if !matches!(model.step, Step::Sending(_)) {
                        lines.push("  Esc     Cancel".to_string());
                    }
                    let mut facts = facts(chosen);
                    if let Step::Failed(_, why) = &model.step {
                        if let Some(inside) = failure_words(why).1 {
                            facts.push(("What the network said", inside.to_string()));
                        }
                    }
                    lines.extend(details(model, &facts));
                }
            }
            lines.push(String::new());
            lines.push("Apps you always trust".to_string());
            lines.push(
                "  These apps update a service of yours without asking you each time.".to_string(),
            );
            if model.not_followed {
                lines.push(format!("  {NOT_FOLLOWED}"));
            }
            if model.trusted.is_empty() {
                lines.push("  No app is trusted.".to_string());
            }
            for (at, row) in model.trusted.iter().enumerate() {
                let mark = if at == model.selected { ">" } else { " " };
                let whose = match &row.account == user {
                    true => String::new(),
                    false => format!("for @{}, ", row.account),
                };
                lines.push(format!(
                    "{mark} @{:<14} {whose}since {}   (x: remove)",
                    row.app,
                    when(row.since)
                ));
            }
        }
    }
    if !model.message.is_empty() {
        lines.push(String::new());
        lines.push(format!("  {}", model.message));
    }
    lines
}
