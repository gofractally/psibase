//! What the Profiles view shows and does, apart from the terminal: the
//! answers of its two live queries as they come, the keys, and the lines.
//!
//! EVERYTHING READ COMES FROM THE LIVE QUERIES ([`Model::me`],
//! [`Model::decisions`]): after a save, a picture taken away, a permission
//! taken back or a request decided, the view asks nothing again; the
//! plugin answers the open queries anew (first as not yet confirmed, where
//! the chain has yet to say), and that is what is drawn.

use crate::queries::{decisions, me};
use psibase_client_plugin::live::Live;

pub const HINT: &str =
    "e edit your profile   c choose a picture   p remove your picture   ↑↓ an app   x stop it reading   Esc leave";
/// While an app the user said no to is the one pointed at.
pub const DECLINED_HINT: &str =
    "a allow it   g ask me again   ↑↓ an app   e edit your profile   c choose a picture   Esc leave";
pub const EDIT_HINT: &str = "Tab the other field   Enter save   Esc cancel";
pub const ASK_HINT: &str = "a allow   d don't allow";
/// Under the profile, only while changes made elsewhere do not arrive by
/// themselves.
pub const NOT_FOLLOWED: &str =
    "Not updating by itself right now. It refreshes when you open this view or make a change.";

/// The user's own profile, as last answered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    pub account: String,
    pub display_name: String,
    pub bio: String,
    pub has_picture: bool,
    pub provider: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Granted {
    pub app: String,
    pub since: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asking {
    pub id: String,
    pub app: String,
    pub origin: String,
    pub account: String,
    pub why: String,
}

/// What the view asks its plugin to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Save {
        display_name: String,
        bio: String,
    },
    RemovePicture,
    /// The user chooses a picture among their own files: the host shows its
    /// chooser and the plugin reads the file from the host. No byte of it
    /// passes through this view.
    ChoosePicture,
    Revoke {
        app: String,
    },
    /// An app the user said no to is let read after all.
    Grant {
        app: String,
    },
    /// A no is forgotten: the app is asked about the next time.
    AskAgain {
        app: String,
    },
    Answer {
        id: String,
        app: String,
        allow: bool,
    },
    Leave,
}

/// What became of it: done, or why not (in words).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Saved(Result<(), String>),
    PictureRemoved(Result<(), String>),
    /// True: a picture was set. False: nothing was chosen.
    PictureChosen(Result<bool, String>),
    Granted {
        app: String,
        result: Result<(), String>,
    },
    AskedAgain {
        app: String,
        result: Result<(), String>,
    },
    Revoked {
        app: String,
        result: Result<(), String>,
    },
    Answered {
        app: String,
        allow: bool,
        result: Result<(), String>,
    },
}

/// How a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Head,
    Dim,
    Bold,
    Good,
    Bad,
}

/// A line of the screen: its text, how it is drawn, and the key pointing
/// at it presses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    pub kind: Kind,
    pub hit: Option<String>,
}

fn row(kind: Kind, text: impl Into<String>) -> Row {
    Row {
        text: text.into(),
        kind,
        hit: None,
    }
}

#[derive(Debug, Default)]
pub struct Model {
    pub mine: Option<Mine>,
    /// What is shown of the user's own profile includes what the chain has
    /// not yet said.
    pub unconfirmed: bool,
    /// Changes to the user's own profile made elsewhere do not arrive by
    /// themselves now, as its last answer said.
    pub not_followed: bool,
    pub granted: Vec<Granted>,
    /// The apps the user said no to: a no is kept as a yes is.
    pub declined: Vec<Granted>,
    pub waiting: Vec<Asking>,
    /// The app pointed at: one of `granted`, then one of `declined`.
    pub selected: usize,
    /// Editing: the display name and the words, and which is typed into.
    pub edit: Option<([String; 2], usize)>,
    /// The request the user is deciding now (its id): one the client
    /// presented this view for, or one chosen from those that wait.
    pub asking: Option<String>,
    pub message: String,
    pub failed: bool,
}

/// Days since 1970 to a date, for "since".
pub fn when(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let z = days + 719_468;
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

impl Model {
    fn say(&mut self, result: Result<String, String>) {
        (self.message, self.failed) = match result {
            Ok(text) => (text, false),
            Err(text) => (text, true),
        };
    }

    /// An answer of the live query of the user's own profile.
    pub fn me(&mut self, item: Result<Live, String>) {
        let read = item.and_then(|live| match me::read(&live.answer) {
            Ok(me::Answer::Data {
                data: Some(me::Data { me: Some(mine) }),
                ..
            }) => Ok((live.pending, live.followed, mine)),
            Ok(me::Answer::Data { errors, .. }) => Err(errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_default()),
            Ok(me::Answer::Refused(why)) => Err(why),
            Ok(me::Answer::OtherDefinitions) => {
                Err("Profiles was updated: open it again.".to_string())
            }
            Err(why) => Err(why.to_string()),
        });
        match read {
            Ok((pending, followed, mine)) => {
                self.unconfirmed = pending;
                self.not_followed = !followed;
                self.mine = Some(Mine {
                    account: mine.account,
                    display_name: mine.display_name,
                    bio: mine.bio,
                    has_picture: !mine.picture.is_empty(),
                    provider: mine.provider,
                });
            }
            Err(why) => self.say(Err(why)),
        }
    }

    /// An answer of the live query of the user's decisions.
    pub fn decisions(&mut self, item: Result<Live, String>) {
        let read = item.and_then(|live| match decisions::read(&live.answer) {
            Ok(decisions::Answer::Data {
                data:
                    Some(decisions::Data {
                        permissions: Some(permissions),
                        declined: Some(declined),
                        requests: Some(requests),
                    }),
                ..
            }) => Ok((permissions, declined, requests)),
            Ok(decisions::Answer::Data { errors, .. }) => Err(errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_default()),
            Ok(decisions::Answer::Refused(why)) => Err(why),
            Ok(decisions::Answer::OtherDefinitions) => {
                Err("Profiles was updated: open it again.".to_string())
            }
            Err(why) => Err(why.to_string()),
        });
        match read {
            Ok((permissions, declined, requests)) => {
                self.declined = declined
                    .into_iter()
                    .map(|row| Granted {
                        app: row.app,
                        since: row.since,
                    })
                    .collect();
                self.granted = permissions
                    .into_iter()
                    .map(|row| Granted {
                        app: row.app,
                        since: row.since,
                    })
                    .collect();
                self.waiting = requests
                    .into_iter()
                    .map(|row| Asking {
                        id: row.id,
                        app: row.app,
                        origin: row.origin,
                        account: row.account,
                        why: row.why,
                    })
                    .collect();
                self.selected = self.selected.min(self.apps().saturating_sub(1));
            }
            Err(why) => self.say(Err(why)),
        }
    }

    /// The request being decided, while it still waits.
    pub fn request(&self) -> Option<&Asking> {
        let id = self.asking.as_ref()?;
        self.waiting.iter().find(|ask| ask.id == *id)
    }

    /// How many apps are listed: those let read, then those said no to.
    fn apps(&self) -> usize {
        self.granted.len() + self.declined.len()
    }

    /// The app the user said no to that is pointed at, if one is.
    fn declined_selected(&self) -> Option<&Granted> {
        self.selected
            .checked_sub(self.granted.len())
            .and_then(|at| self.declined.get(at))
    }

    pub fn hint(&self) -> &'static str {
        if self.request().is_some() {
            ASK_HINT
        } else if self.edit.is_some() {
            EDIT_HINT
        } else if self.declined_selected().is_some() {
            DECLINED_HINT
        } else {
            HINT
        }
    }

    /// The client brought this view to the front for a request.
    pub fn present(&mut self, request: &str) {
        self.asking = Some(request.to_string());
        self.message.clear();
        self.failed = false;
    }

    pub fn press(&mut self, code: &str, ctrl: bool) -> Vec<Ask> {
        if let Some(ask) = self.request().cloned() {
            let allow = match code {
                "a" => true,
                "d" | "Esc" => false,
                _ => return Vec::new(),
            };
            self.asking = None;
            return vec![Ask::Answer {
                id: ask.id,
                app: ask.app,
                allow,
            }];
        }
        // (A request that was decided elsewhere meanwhile is not waited for.)
        self.asking = None;
        if let Some((fields, focus)) = &mut self.edit {
            match code {
                "Esc" => self.edit = None,
                "Tab" | "Up" | "Down" | "BackTab" => *focus = 1 - *focus,
                "Enter" => {
                    let [display_name, bio] = fields.clone();
                    self.edit = None;
                    self.message.clear();
                    self.failed = false;
                    return vec![Ask::Save { display_name, bio }];
                }
                "Backspace" => {
                    fields[*focus].pop();
                }
                c if c.chars().count() == 1 && !ctrl => fields[*focus].push_str(c),
                _ => {}
            }
            return Vec::new();
        }
        match code {
            "Esc" | "q" => return vec![Ask::Leave],
            "e" => {
                let mine = self.mine.clone().unwrap_or_default();
                self.edit = Some(([mine.display_name, mine.bio], 0));
            }
            "p" => {
                if self.mine.as_ref().is_some_and(|mine| mine.has_picture) {
                    self.message.clear();
                    self.failed = false;
                    return vec![Ask::RemovePicture];
                }
            }
            "c" => {
                self.message.clear();
                self.failed = false;
                return vec![Ask::ChoosePicture];
            }
            // An app pointed at: selected (x then takes a permission back;
            // a and g change a no).
            row if row.starts_with("row:") => {
                if let Ok(row) = row[4..].parse::<usize>() {
                    self.selected = row.min(self.apps().saturating_sub(1));
                }
            }
            "Up" | "k" => self.selected = self.selected.saturating_sub(1),
            "Down" | "j" => self.selected = (self.selected + 1).min(self.apps().saturating_sub(1)),
            "a" => {
                if let Some(declined) = self.declined_selected() {
                    return vec![Ask::Grant {
                        app: declined.app.clone(),
                    }];
                }
            }
            "g" => {
                if let Some(declined) = self.declined_selected() {
                    return vec![Ask::AskAgain {
                        app: declined.app.clone(),
                    }];
                }
            }
            // A request that waits: decide it now.
            "r" => self.asking = self.waiting.first().map(|ask| ask.id.clone()),
            "x" => {
                if let Some(granted) = self.granted.get(self.selected) {
                    return vec![Ask::Revoke {
                        app: granted.app.clone(),
                    }];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// What became of something asked. What is shown does not change by
    /// this: the live queries say.
    pub fn heard(&mut self, heard: Heard) {
        let said = match heard {
            Heard::Saved(result) => result.map(|_| "Saved".to_string()),
            Heard::PictureRemoved(result) => result.map(|_| "Your picture was removed".to_string()),
            Heard::PictureChosen(result) => result.map(|set| match set {
                true => "Your picture was set".to_string(),
                false => "No file was chosen".to_string(),
            }),
            Heard::Granted { app, result } => result.map(|_| format!("{app} may read profiles")),
            Heard::AskedAgain { app, result } => result.map(|_| {
                format!("{app} is asked about again the next time it wants to read profiles")
            }),
            Heard::Revoked { app, result } => result.map(|_| {
                format!("{app} may no longer read profiles: it is asked about again next time")
            }),
            Heard::Answered { app, allow, result } => result.map(|_| match allow {
                true => format!("{app} may read profiles"),
                false => format!("{app} may not read profiles"),
            }),
        };
        self.say(said);
    }
}

/// The screen, line by line; and where the cursor is, if a field is typed into.
pub fn lines(model: &Model) -> (Vec<Row>, Option<(u16, u16)>) {
    // A request to decide: the whole screen is this, explained by
    // Profiles, which is the one that knows what is asked of it.
    if let Some(ask) = model.request() {
        let app = ask.app.as_str();
        let mut rows = vec![
            row(Kind::Head, format!("{app} asks to read profiles")),
            row(Kind::Plain, ""),
            row(
                Kind::Plain,
                format!("  The app {app} asks Profiles to let it read people's profiles:"),
            ),
            row(
                Kind::Plain,
                "    their display name, the words they wrote about themselves, their picture.",
            ),
        ];
        if !ask.why.is_empty() {
            rows.push(row(Kind::Plain, format!("  It says: {}", ask.why)));
        }
        rows.push(row(
            Kind::Plain,
            match ask.account.is_empty() {
                true => format!("  It asked while you were in the app {}.", ask.origin),
                false => format!(
                    "  It asked while you were in the app {} (it wanted the profile of {}).",
                    ask.origin, ask.account
                ),
            },
        ));
        rows.extend([
            row(Kind::Plain, ""),
            row(
                Kind::Plain,
                format!("  If you allow it, Profiles remembers: {app} is not asked about again,"),
            ),
            row(
                Kind::Plain,
                "  and you can take it back here, in Profiles, at any time.",
            ),
            row(
                Kind::Plain,
                format!("  If you don't, {app} shows plain account names."),
            ),
            row(Kind::Plain, ""),
            Row {
                hit: Some("a".to_string()),
                ..row(Kind::Bold, format!("  a   Allow {app} to read profiles"))
            },
            Row {
                hit: Some("d".to_string()),
                ..row(Kind::Bold, "  d   Don't allow")
            },
            row(Kind::Plain, ""),
            row(
                if model.failed { Kind::Bad } else { Kind::Good },
                format!("  {}", model.message),
            ),
        ]);
        return (rows, None);
    }
    let mut rows = vec![row(
        Kind::Head,
        match model.unconfirmed {
            true => "Your profile   (saving…)",
            false => "Your profile",
        },
    )];
    let mut cursor = None;
    match (&model.edit, &model.mine) {
        (Some((fields, focus)), _) => {
            rows.push(row(Kind::Plain, format!("  Display name   {}", fields[0])));
            rows.push(row(Kind::Plain, format!("  About you      {}", fields[1])));
            cursor = Some((
                17 + fields[*focus].chars().count() as u16,
                1 + *focus as u16,
            ));
        }
        (None, None) => rows.push(row(Kind::Dim, "  …")),
        (None, Some(mine)) => {
            let or = |text: &str| match text.is_empty() {
                true => "(none)".to_string(),
                false => text.to_string(),
            };
            // The profile's lines: pointing at them edits it.
            let edit = |text: String| Row {
                hit: Some("e".to_string()),
                ..row(Kind::Plain, text)
            };
            rows.push(edit(format!("  Account        {}", mine.account)));
            rows.push(edit(format!("  Display name   {}", or(&mine.display_name))));
            rows.push(edit(format!("  About you      {}", or(&mine.bio))));
            // The picture's line: pointing at it chooses one.
            rows.push(Row {
                hit: Some("c".to_string()),
                ..row(
                    Kind::Plain,
                    format!(
                        "  Picture        {}",
                        if mine.has_picture {
                            "yes   (c: choose another, p: remove it)"
                        } else {
                            "(none)   (c: choose one — PNG, JPEG, WebP or GIF, at most 100 KiB)"
                        }
                    ),
                )
            });
            rows.push(row(
                Kind::Plain,
                format!("  Provider       {}", or(&mine.provider)),
            ));
            if model.not_followed {
                rows.push(row(Kind::Dim, format!("  {NOT_FOLLOWED}")));
            }
        }
    }
    rows.push(row(Kind::Plain, ""));
    rows.push(row(
        Kind::Head,
        "Apps you let read profiles (names, words, pictures)",
    ));
    if model.granted.is_empty() {
        rows.push(row(
            Kind::Dim,
            "  None. An app that wants to is asked about, once.",
        ));
    }
    for (i, granted) in model.granted.iter().enumerate() {
        let chosen = i == model.selected;
        rows.push(Row {
            hit: Some(format!("row:{i}")),
            ..row(
                if chosen { Kind::Bold } else { Kind::Plain },
                format!(
                    "{} {:<14} since {}",
                    if chosen { "▸" } else { " " },
                    granted.app,
                    when(granted.since)
                ),
            )
        });
    }
    if !model.declined.is_empty() {
        rows.push(row(Kind::Plain, ""));
        rows.push(row(Kind::Head, "Apps you said no to"));
        for (i, declined) in model.declined.iter().enumerate() {
            let at = model.granted.len() + i;
            let chosen = at == model.selected;
            rows.push(Row {
                hit: Some(format!("row:{at}")),
                ..row(
                    if chosen { Kind::Bold } else { Kind::Plain },
                    format!(
                        "{} {:<14} since {}{}",
                        if chosen { "▸" } else { " " },
                        declined.app,
                        when(declined.since),
                        if chosen {
                            "   (a: allow, g: ask me again)"
                        } else {
                            ""
                        }
                    ),
                )
            });
        }
    }
    if !model.waiting.is_empty() {
        rows.push(row(Kind::Plain, ""));
        rows.push(row(Kind::Head, "Waiting for your decision"));
        for ask in &model.waiting {
            rows.push(Row {
                hit: Some("r".to_string()),
                ..row(
                    Kind::Plain,
                    format!("  {} asks to read profiles   (r: decide)", ask.app),
                )
            });
        }
    }
    rows.push(row(Kind::Plain, ""));
    rows.push(row(
        if model.failed { Kind::Bad } else { Kind::Good },
        format!("  {}", model.message),
    ));
    (rows, cursor)
}
