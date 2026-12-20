//! What the nft view shows and does, apart from the terminal: the answers
//! of its live query as they come, the keys, and the lines.
//!
//! EVERYTHING SHOWN COMES FROM THE LIVE QUERY ([`Model::mine`]). After an
//! NFT is made, given, accepted, taken back or burned, or an issuer is
//! added or stopped, the view asks nothing again and changes nothing it
//! shows: the plugin answers the open query anew (first as not yet
//! confirmed, where the chain has yet to say), and that is drawn.
//!
//! WHAT IS THE VIEW'S OWN: the line pointed at, what is being typed, and
//! which lines of a long list are in sight.

use crate::queries::mine;
use nft_client_api as api;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::term::numbered::scrolled;

pub const UPDATED: &str = "The nft app was updated: open it again.";
/// Under the title, only while changes made elsewhere do not arrive by
/// themselves.
pub const NOT_FOLLOWED: &str =
    "Not updating by itself right now. It refreshes when you open this view or do something.";
pub const SIGN_IN: &str = "Sign in to see your NFTs.";
/// The screen's title: the app's name, as its page is titled.
pub const TITLE: &str = "Nifty";
pub const SENDING: &str = "Sending…";
pub const NOT_BURNED: &str = "Not burned.";

/// The most bytes of a memo that can be typed: what the plugin's `give`
/// takes ("at most 80 bytes"). The plugin is the judge; this only stops
/// the field.
pub const MEMO_BYTES: usize = 80;

/// The keys that do something whatever is pointed at.
pub const KEYS: &str = "n new   + issuer   ↑↓ move   ? help   Esc leave";
pub const GIVE_KEYS: &str = "Tab the other field   Enter give it   Esc cancel";
pub const ISSUER_KEYS: &str = "Enter accept its NFTs at once   Esc cancel";
pub const BURN_KEYS: &str = "y burn it: it cannot be undone   any other key cancel";
pub const HELP_KEYS: &str = "any key closes";

/// The help panel (`?` or `i`).
pub const HELP: [&str; 5] = [
    "Offer            g gives an NFT to an account. It stays yours until accepted.",
    "Accept           a takes an NFT offered to you. From then on it is yours.",
    "Take back        t withdraws your offer, any time before it is accepted.",
    "Accept at once   An NFT one of these issuers made is yours as soon as sent.",
    "Burn             b destroys an NFT of yours for good.",
];

/// An NFT the account owns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    pub id: u32,
    pub issuer: String,
    /// The account it is on offer to; empty: it is not on offer.
    pub offered_to: String,
}

/// An NFT offered to the account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offer {
    pub id: u32,
    pub issuer: String,
    pub from: String,
}

/// The account's own, as last answered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    pub account: String,
    pub owned: Vec<Held>,
    pub incoming: Vec<Offer>,
    /// The issuers whose NFTs are accepted at once.
    pub auto_accept: Vec<String>,
    /// The plugin's lists are cut.
    pub more: bool,
}

/// A line that can be pointed at: what a key then acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// An NFT the account owns.
    Owned(u32),
    /// An NFT offered to the account.
    Offered(u32),
    /// An issuer whose NFTs are accepted at once.
    Issuer(String),
}

/// What the view asks its plugin to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Mint,
    Give {
        id: u32,
        to: String,
        memo: String,
    },
    /// Accept the NFT offered.
    Take {
        id: u32,
    },
    TakeBack {
        id: u32,
    },
    Burn {
        id: u32,
    },
    /// Accept the NFTs of `issuer` at once (`on`), or stop.
    AutoAccept {
        issuer: String,
        on: bool,
    },
    Leave,
}

/// What is being typed or asked, in place of the keys of the lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// Giving the NFT `id`: the account's name and the memo, and which
    /// of the two is typed into.
    Give {
        id: u32,
        fields: [String; 2],
        focus: usize,
    },
    /// An issuer to accept at once: its name, as typed so far.
    Issuer(String),
    /// Burn the NFT? It cannot be undone: `y` burns it.
    Burn(u32),
    Help,
}

/// How a piece of a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Head,
    Dim,
    Bold,
    Good,
    Bad,
    /// A question that must not be missed.
    Warn,
    /// An account's name: the one style kept for names.
    Name,
}

/// A line of the screen: its pieces, and the key that pointing at it
/// presses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub parts: Vec<(Kind, String)>,
    pub hit: Option<String>,
}

impl Row {
    pub fn text(&self) -> String {
        self.parts.iter().map(|(_, text)| text.as_str()).collect()
    }
}

fn row(kind: Kind, text: impl Into<String>) -> Row {
    Row {
        parts: vec![(kind, text.into())],
        hit: None,
    }
}

fn plain(text: impl Into<String>) -> (Kind, String) {
    (Kind::Plain, text.into())
}

/// THE ONE PLACE an account's name is written in this view: `@name`,
/// whole, in the style kept for names. Only for a name the plugin gave as
/// an account's: never for what is being typed.
pub fn account(name: &str) -> (Kind, String) {
    (Kind::Name, format!("@{name}"))
}

/// The screen: the title, the lists, and what stays in sight under them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub head: Vec<Row>,
    /// The three lists: scrolled where they do not fit ([`window`]).
    pub body: Vec<Row>,
    /// What is being typed or asked, and what was said of what was done.
    pub foot: Vec<Row>,
    /// The line of `body` that is pointed at.
    pub pointed: Option<usize>,
    /// Where the text cursor is while a field is typed into: the column,
    /// and the line of `foot`.
    pub cursor: Option<(u16, u16)>,
}

impl Shown {
    /// Every line, as text.
    pub fn text(&self) -> Vec<String> {
        self.head
            .iter()
            .chain(&self.body)
            .chain(&self.foot)
            .map(Row::text)
            .collect()
    }
}

#[derive(Debug, Default)]
pub struct Model {
    /// None: not answered yet, or nobody is signed in.
    pub mine: Option<Mine>,
    pub signed_out: bool,
    /// What is shown includes what the chain has not yet said, as the
    /// last answer said.
    pub unconfirmed: bool,
    /// The chain's events do not reach the plugin now, as the last answer
    /// said.
    pub not_followed: bool,
    /// The line pointed at, and its place among those that can be.
    pub selected: Option<Target>,
    pub at: usize,
    pub entry: Option<Entry>,
    pub message: String,
    pub failed: bool,
}

/// Whether a key is a character to put into a field.
fn typed(code: &str, ctrl: bool) -> bool {
    !ctrl && code.chars().count() == 1
}

impl Model {
    fn say(&mut self, result: Result<String, String>) {
        (self.message, self.failed) = match result {
            Ok(text) => (text, false),
            // (As it was worded, on one line: a line break in it is a space.)
            Err(text) => (text.replace(['\r', '\n', '\t'], " "), true),
        };
    }

    fn hush(&mut self) {
        self.message.clear();
        self.failed = false;
    }

    /// An answer of the live query.
    pub fn mine(&mut self, item: Result<Live, String>) {
        let read = item.and_then(|live| match mine::read(&live.answer) {
            Ok(mine::Answer::Data { data, errors }) => {
                Ok((live.pending, live.followed, data, errors))
            }
            Ok(mine::Answer::Refused(why)) => Err(why),
            Ok(mine::Answer::OtherDefinitions) => Err(UPDATED.to_string()),
            Err(why) => Err(why.to_string()),
        });
        match read {
            Ok((pending, followed, Some(mine::Data { mine: Some(mine) }), _)) => {
                self.unconfirmed = pending;
                self.not_followed = !followed;
                self.signed_out = false;
                self.mine = Some(Mine {
                    account: mine.account,
                    owned: mine
                        .owned
                        .into_iter()
                        .map(|nft| Held {
                            id: nft.id,
                            issuer: nft.issuer,
                            offered_to: nft.offered_to,
                        })
                        .collect(),
                    incoming: mine
                        .incoming
                        .into_iter()
                        .map(|offer| Offer {
                            id: offer.id,
                            issuer: offer.issuer,
                            from: offer.from,
                        })
                        .collect(),
                    auto_accept: mine.auto_accept,
                    more: mine.more,
                });
                self.keep_selection();
            }
            // The field failed: nobody is signed in, or in the plugin's words.
            Ok((_, _, _, errors)) => {
                let why = errors
                    .first()
                    .map(|e| e.message.clone())
                    .unwrap_or_default();
                if why == api::live::NOT_SIGNED_IN {
                    self.mine = None;
                    self.signed_out = true;
                    self.unconfirmed = false;
                    self.keep_selection();
                } else {
                    self.say(Err(why));
                }
            }
            Err(why) => self.say(Err(why)),
        }
    }

    /// The lines that can be pointed at, in the order they are drawn.
    pub fn targets(&self) -> Vec<Target> {
        let Some(mine) = &self.mine else {
            return Vec::new();
        };
        let owned = mine.owned.iter().map(|nft| Target::Owned(nft.id));
        let offered = mine.incoming.iter().map(|offer| Target::Offered(offer.id));
        let issuers = mine.auto_accept.iter().cloned().map(Target::Issuer);
        owned.chain(offered).chain(issuers).collect()
    }

    fn owned(&self, id: u32) -> Option<&Held> {
        self.mine.as_ref()?.owned.iter().find(|nft| nft.id == id)
    }

    fn on_offer(&self, id: u32) -> bool {
        self.owned(id).is_some_and(|nft| !nft.offered_to.is_empty())
    }

    /// The line pointed at stays the one it was where it is still there;
    /// otherwise the line now at its place is. What was being asked about
    /// an NFT that is no longer the account's is let go of.
    fn keep_selection(&mut self) {
        let targets = self.targets();
        let at = self
            .selected
            .as_ref()
            .and_then(|target| targets.iter().position(|t| t == target))
            .unwrap_or(self.at);
        self.point_at(&targets, at);
        let gone = match &self.entry {
            Some(Entry::Give { id, .. } | Entry::Burn(id)) => self.owned(*id).is_none(),
            _ => false,
        };
        if gone {
            self.entry = None;
        }
    }

    fn point_at(&mut self, targets: &[Target], at: usize) {
        self.at = at.min(targets.len().saturating_sub(1));
        self.selected = targets.get(self.at).cloned();
    }

    /// The one-line key bar: the keys that do something now.
    pub fn hint(&self) -> String {
        let here = match (&self.entry, &self.selected) {
            (Some(Entry::Help), _) => return HELP_KEYS.to_string(),
            (Some(Entry::Burn(_)), _) => return BURN_KEYS.to_string(),
            (Some(Entry::Give { .. }), _) => return GIVE_KEYS.to_string(),
            (Some(Entry::Issuer(_)), _) => return ISSUER_KEYS.to_string(),
            // (An NFT on offer is not offered again: the service refuses a second offer.)
            (None, Some(Target::Owned(id))) if self.on_offer(*id) => "t take back   ",
            (None, Some(Target::Owned(_))) => "g give   b burn   ",
            (None, Some(Target::Offered(_))) => "a accept   ",
            (None, Some(Target::Issuer(_))) => "- stop   ",
            (None, None) => "",
        };
        format!("{here}{KEYS}")
    }

    /// The intent is the plugin's to carry out: said as on its way.
    fn send(&mut self, ask: Ask) -> Vec<Ask> {
        self.say(Ok(SENDING.to_string()));
        vec![ask]
    }

    pub fn press(&mut self, code: &str, ctrl: bool) -> Vec<Ask> {
        match self.entry.take() {
            None => self.key(code),
            // (Any key closes the help, and does nothing else.)
            Some(Entry::Help) => Vec::new(),
            // Burning cannot be undone: only `y` does it.
            Some(Entry::Burn(id)) => match code {
                "y" => self.send(Ask::Burn { id }),
                _ => {
                    self.say(Ok(NOT_BURNED.to_string()));
                    Vec::new()
                }
            },
            Some(Entry::Give {
                id,
                mut fields,
                mut focus,
            }) => {
                match code {
                    "Esc" => return Vec::new(),
                    "Enter" if !fields[0].is_empty() => {
                        let [to, memo] = fields;
                        return self.send(Ask::Give { id, to, memo });
                    }
                    "Tab" | "BackTab" | "Up" | "Down" => focus = 1 - focus,
                    "Backspace" => {
                        fields[focus].pop();
                    }
                    c if typed(c, ctrl)
                        && (focus == 0 || fields[1].len() + c.len() <= MEMO_BYTES) =>
                    {
                        fields[focus].push_str(c)
                    }
                    _ => {}
                }
                self.entry = Some(Entry::Give { id, fields, focus });
                Vec::new()
            }
            Some(Entry::Issuer(mut name)) => {
                match code {
                    "Esc" => return Vec::new(),
                    "Enter" if !name.is_empty() => {
                        return self.send(Ask::AutoAccept {
                            issuer: name,
                            on: true,
                        })
                    }
                    "Backspace" => {
                        name.pop();
                    }
                    c if typed(c, ctrl) => name.push_str(c),
                    _ => {}
                }
                self.entry = Some(Entry::Issuer(name));
                Vec::new()
            }
        }
    }

    /// A key while nothing is being typed or asked.
    fn key(&mut self, code: &str) -> Vec<Ask> {
        let targets = self.targets();
        match (code, self.selected.clone()) {
            ("Esc" | "q", _) => return vec![Ask::Leave],
            ("?" | "i", _) => self.entry = Some(Entry::Help),
            ("Up" | "k", _) => self.point_at(&targets, self.at.saturating_sub(1)),
            ("Down" | "j", _) => self.point_at(&targets, self.at + 1),
            // A line pointed at with the mouse.
            (line, _) if line.starts_with("row:") => {
                if let Ok(at) = line[4..].parse::<usize>() {
                    self.point_at(&targets, at);
                }
            }
            ("n", _) => return self.send(Ask::Mint),
            ("+", _) => {
                self.hush();
                self.entry = Some(Entry::Issuer(String::new()));
            }
            ("g", Some(Target::Owned(id))) if !self.on_offer(id) => {
                self.hush();
                self.entry = Some(Entry::Give {
                    id,
                    fields: Default::default(),
                    focus: 0,
                });
            }
            ("t", Some(Target::Owned(id))) if self.on_offer(id) => {
                return self.send(Ask::TakeBack { id })
            }
            ("b", Some(Target::Owned(id))) if !self.on_offer(id) => {
                self.hush();
                self.entry = Some(Entry::Burn(id));
            }
            ("a", Some(Target::Offered(id))) => return self.send(Ask::Take { id }),
            ("-", Some(Target::Issuer(issuer))) => {
                return self.send(Ask::AutoAccept { issuer, on: false })
            }
            _ => {}
        }
        Vec::new()
    }

    /// What became of something asked: done, or why not, in the plugin's
    /// words. What is shown does not change by this: the live query says.
    pub fn heard(&mut self, ask: Ask, result: Result<(), String>) {
        let said = result.map(|()| {
            match ask {
                Ask::Mint => "Made.",
                Ask::Give { .. } => "Sent.",
                Ask::Take { .. } => "Accepted.",
                Ask::TakeBack { .. } => "Taken back.",
                Ask::Burn { .. } => "Burned.",
                Ask::AutoAccept { on: true, .. } => "Added.",
                Ask::AutoAccept { on: false, .. } => "Stopped.",
                Ask::Leave => "",
            }
            .to_string()
        });
        self.say(said);
    }
}

/// A list's heading, with how many it has; one dim word where it has none.
fn section(body: &mut Vec<Row>, label: &str, count: usize) {
    body.push(row(Kind::Plain, ""));
    let mut parts = vec![(Kind::Head, label.to_string())];
    if count > 0 {
        parts.push((Kind::Dim, format!("  {count}")));
    }
    body.push(Row { parts, hit: None });
    if count == 0 {
        body.push(row(Kind::Dim, "   None"));
    }
}

/// The screen, line by line.
pub fn lines(model: &Model) -> Shown {
    // The app's name (its account is `nft`).
    let mut title = vec![(Kind::Head, TITLE.to_string())];
    if let Some(mine) = &model.mine {
        title.push(plain("   "));
        title.push(account(&mine.account));
    }
    if model.unconfirmed {
        title.push((Kind::Head, "   (sending…)".to_string()));
    }
    let mut head = vec![Row {
        parts: title,
        hit: None,
    }];
    if model.not_followed {
        head.push(row(Kind::Dim, format!("  {NOT_FOLLOWED}")));
    }

    let mut body = Vec::new();
    let mut pointed = None;
    match &model.mine {
        None => {
            body.push(row(Kind::Plain, ""));
            body.push(row(
                Kind::Dim,
                match model.signed_out {
                    true => format!("   {SIGN_IN}"),
                    false => "   …".to_string(),
                },
            ));
        }
        Some(mine) => {
            // A line that can be pointed at: marked where it is, and it
            // says its place to the mouse.
            let mut at = 0usize;
            let mut point =
                |body: &mut Vec<Row>, target: Target, mut parts: Vec<(Kind, String)>| {
                    let chosen = model.selected.as_ref() == Some(&target);
                    if chosen {
                        pointed = Some(body.len());
                        for part in &mut parts {
                            if part.0 == Kind::Plain {
                                part.0 = Kind::Bold;
                            }
                        }
                    }
                    parts.insert(
                        0,
                        (
                            if chosen { Kind::Bold } else { Kind::Plain },
                            if chosen { " ▸ " } else { "   " }.to_string(),
                        ),
                    );
                    body.push(Row {
                        parts,
                        hit: Some(format!("row:{at}")),
                    });
                    at += 1;
                };
            // The columns: an id, and after an issuer's name.
            let ids = mine.owned.iter().map(|nft| nft.id);
            let ids = ids.chain(mine.incoming.iter().map(|offer| offer.id));
            let id_wide = ids.map(|id| id.to_string().len()).max().unwrap_or(0) + 4;
            let number = |id: u32| plain(format!("{:<id_wide$}", format!("#{id}")));
            let wide = |name: &String| name.chars().count();
            let after = |name: &String, widest: usize| " ".repeat(widest - wide(name) + 3);

            section(&mut body, "Yours", mine.owned.len());
            let widest = mine.owned.iter().map(|nft| wide(&nft.issuer)).max();
            for nft in &mine.owned {
                let mut parts = vec![number(nft.id), account(&nft.issuer)];
                if !nft.offered_to.is_empty() {
                    let gap = after(&nft.issuer, widest.unwrap_or(0));
                    parts.push(plain(format!("{gap}→ ")));
                    parts.push(account(&nft.offered_to));
                    parts.push((Kind::Dim, "  waiting".to_string()));
                }
                point(&mut body, Target::Owned(nft.id), parts);
            }

            section(&mut body, "Offered to you", mine.incoming.len());
            let widest = mine.incoming.iter().map(|offer| wide(&offer.issuer)).max();
            for offer in &mine.incoming {
                let gap = after(&offer.issuer, widest.unwrap_or(0));
                point(
                    &mut body,
                    Target::Offered(offer.id),
                    vec![
                        number(offer.id),
                        account(&offer.issuer),
                        plain(format!("{gap}from ")),
                        account(&offer.from),
                    ],
                );
            }

            section(&mut body, "Accept at once", mine.auto_accept.len());
            for issuer in &mine.auto_accept {
                point(
                    &mut body,
                    Target::Issuer(issuer.clone()),
                    vec![account(issuer)],
                );
            }
        }
    }

    let mut foot = vec![row(Kind::Plain, "")];
    if model.mine.as_ref().is_some_and(|mine| mine.more) {
        foot.push(row(
            Kind::Dim,
            format!("  Lists are cut at {}.", api::live::MOST),
        ));
    }
    let mut cursor = None;
    match &model.entry {
        Some(Entry::Help) => {
            foot.extend(
                HELP.iter()
                    .map(|line| row(Kind::Plain, format!("  {line}"))),
            );
        }
        Some(Entry::Give { id, fields, focus }) => {
            foot.push(row(Kind::Bold, format!("  Give #{id}")));
            let to = format!("    To     {}", fields[0]);
            let memo = format!("    Memo   {}", fields[1]);
            cursor = Some((
                [&to, &memo][*focus].chars().count() as u16,
                (foot.len() + *focus) as u16,
            ));
            foot.push(row(Kind::Plain, to));
            foot.push(Row {
                parts: vec![
                    plain(memo),
                    (Kind::Dim, format!("   {}/{MEMO_BYTES}", fields[1].len())),
                ],
                hit: None,
            });
        }
        Some(Entry::Issuer(name)) => {
            let text = format!("  Accept at once the NFTs of   {name}");
            cursor = Some((text.chars().count() as u16, foot.len() as u16));
            foot.push(row(Kind::Bold, text));
        }
        Some(Entry::Burn(_)) | None => {}
    }
    match &model.entry {
        Some(Entry::Help) => {}
        Some(Entry::Burn(id)) => foot.push(row(
            Kind::Warn,
            format!("  Burn #{id}? It cannot be undone."),
        )),
        _ => foot.push(row(
            if model.failed { Kind::Bad } else { Kind::Good },
            format!("  {}", model.message),
        )),
    }
    Shown {
        head,
        body,
        foot,
        pointed,
        cursor,
    }
}

/// Which lines of the lists are drawn where the screen has `height`
/// lines, the title above them and the foot under them: the first, and
/// how many. `offset`: the first that was drawn before. The line pointed
/// at is in sight, with the two above it (its list's heading, where it is
/// the list's first), moved by as little as shows them.
pub fn window(shown: &Shown, offset: usize, height: usize) -> (usize, usize) {
    let room = height.saturating_sub(shown.head.len() + shown.foot.len());
    let (start, len) = match shown.pointed {
        Some(at) if room > 2 => (at.saturating_sub(2), at.min(2) + 1),
        Some(at) => (at, 1),
        None => (0, 0),
    };
    let offset = scrolled(offset, start, len, shown.body.len(), room);
    (offset, room.min(shown.body.len() - offset))
}
