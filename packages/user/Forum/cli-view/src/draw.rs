//! Drawing the view's state with ratatui. Changes nothing but where the
//! screen begins (`top`), which follows the selection.
//!
//! WHOSE WORDS: names, descriptions, titles and posts are written by
//! other people. Every one goes through [`clean`] (or [`wrap`], which
//! cleans) before it is drawn, so nothing they wrote reaches the terminal
//! as a control sequence; none is ever styled as an account. An account's
//! name is drawn by [`account`] and by nothing else.

use crate::{Forum, Place, Row, HELP};
use forum_client_api as api;
use psibase_client_plugin::term;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// The style kept for the names of accounts, as in every terminal view.
pub const NAME: Style = Style::new()
    .fg(Color::LightMagenta)
    .add_modifier(Modifier::BOLD);
const DIM: Style = Style::new().fg(Color::DarkGray);
const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
const HEAD: Style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);

/// THE ONE PLACE an account's name is drawn in this view: `@name`, whole,
/// in the style kept for names. The `@` is the mark that does not depend
/// on colour. Only for names the plugin gave as accounts: never for a
/// display name, never for text somebody wrote.
pub fn account(name: &str) -> Span<'static> {
    Span::styled(format!("@{}", clean(name)), NAME)
}

/// A member, where the plugin may answer "no such member" (an empty name).
fn member(of: &api::MemberRef) -> Span<'static> {
    if of.account.is_empty() {
        Span::styled("(nobody)", DIM)
    } else {
        account(&of.account)
    }
}

/// Whether a character changes what a terminal does or where text
/// appears to be, rather than being text: the control characters (ESC and
/// the C1 controls among them) and the marks that reorder or hide text.
fn unsafe_char(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{061C}' | '\u{FEFF}')
}

/// Text somebody wrote, made safe for one line of a terminal: a tab or a
/// line break is a space, and every other character that is not text is
/// shown as `�`, so a sequence that would have moved the cursor or changed
/// a colour is seen to be there and does nothing.
pub fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| *c != '\r')
        .map(|c| match c {
            '\t' | '\n' => ' ',
            c if unsafe_char(c) => '\u{FFFD}',
            c => c,
        })
        .collect()
}

/// Text somebody wrote as lines no wider than `width`, each cleaned. A
/// word is kept whole (an account's name is never broken) unless it alone
/// is wider than a line.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let paragraph = clean(paragraph);
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split(' ') {
            let mut word: Vec<char> = word.chars().collect();
            if used > 0 && used + 1 + word.len() > width {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            while word.len() > width {
                lines.push(word.drain(..width).collect());
            }
            if used > 0 {
                line.push(' ');
                used += 1;
            }
            used += word.len();
            line.extend(word);
        }
        lines.push(line);
    }
    lines
}

/// A line of a post, with the accounts the post MENTIONS marked: `@name`
/// is styled where `name` is one of the post's `mentions`, whole, and
/// nowhere else. Any other `@word` is the writer's text and stays text.
fn said(line: &str, mentions: &[api::MemberRef]) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut rest = line;
    'text: while !rest.is_empty() {
        let mut from = 0;
        while let Some(at) = rest[from..].find('@').map(|i| i + from) {
            let after = &rest[at + 1..];
            let names = mentions
                .iter()
                .map(|m| m.account.as_str())
                .filter(|n| !n.is_empty() && after.starts_with(n));
            let found = names.max_by_key(|n| n.len()).filter(|n| {
                !after[n.len()..]
                    .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            });
            if let Some(found) = found {
                if at > 0 {
                    spans.push(Span::raw(rest[..at].to_string()));
                }
                spans.push(account(found));
                rest = &after[found.len()..];
                continue 'text;
            }
            from = at + 1;
        }
        spans.push(Span::raw(rest.to_string()));
        break;
    }
    spans
}

/// A date, from seconds since 1970 (civil-from-days).
fn date(seconds: u32) -> String {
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

/// " · active 5m", or nothing where there was no activity.
fn active(seconds: u32) -> String {
    if seconds == 0 {
        String::new()
    } else {
        format!(" · active {}", ago(seconds))
    }
}

/// How long ago: "5m", "3h", "12d", then the date.
fn ago(seconds: u32) -> String {
    let now = psibase_client_plugin::now_ms() / 1000;
    let since = now.saturating_sub(seconds as u64);
    match since {
        _ if seconds == 0 => String::new(),
        0..=3599 => format!("{}m", (since / 60).max(1)),
        3600..=86_399 => format!("{}h", since / 3600),
        86_400..=2_591_999 => format!("{}d", since / 86_400),
        _ => date(seconds),
    }
}

fn role(role: u8) -> &'static str {
    match role {
        0 => "member",
        1 => "moderator",
        2 => "admin",
        255 => "left",
        _ => "?",
    }
}

fn count(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What is drawn: lines, and for each the row it belongs to.
struct Out {
    lines: Vec<Line<'static>>,
    of: Vec<Option<usize>>,
    width: usize,
    selected: usize,
}

impl Out {
    fn head(&mut self, line: impl Into<Line<'static>>) {
        self.lines.push(line.into());
        self.of.push(None);
    }
    fn title(&mut self, text: &str) {
        self.head(Line::styled(text.to_string(), HEAD));
    }
    fn dim(&mut self, text: impl Into<String>) {
        self.head(Line::styled(text.into(), DIM));
    }
    /// Words somebody wrote, wrapped under a heading.
    fn written(&mut self, text: &str, indent: usize) {
        for line in wrap(text, self.width.saturating_sub(indent)) {
            self.head(format!("{}{line}", " ".repeat(indent)));
        }
    }
    /// A line of row `row`; its first says whether the selection is on it.
    fn row(&mut self, row: usize, mut spans: Vec<Span<'static>>) {
        let first = self.of.last().copied().flatten() != Some(row);
        let mark = if first && row == self.selected {
            "▸ "
        } else {
            "  "
        };
        spans.insert(0, Span::styled(mark, BOLD));
        self.lines.push(Line::from(spans));
        self.of.push(Some(row));
    }
}

fn raw(text: impl Into<String>) -> Span<'static> {
    Span::raw(text.into())
}

fn access(c: &api::Community) -> String {
    let read = if c.members_only {
        "only members read it"
    } else {
        "anyone may read it"
    };
    let join = match (c.invite_only, c.members_invite) {
        (false, _) => "anyone may join",
        (true, true) => "joining is by invitation · members may invite",
        (true, false) => "joining is by invitation · staff invite",
    };
    format!("{read} · {join}")
}

/// What the user is in this community, and what they can do about it.
fn standing(out: &mut Out, view: &api::CommunityView) {
    let c = &view.community;
    let line = match &view.membership {
        Some(m) if m.standing == 3 => format!(
            "You are invited (until {}):  :accept  or  :decline",
            date(m.until)
        ),
        Some(api::Membership { standing: 2, .. }) => {
            "You are banned from this community.".to_string()
        }
        Some(m) => {
            let mut text = format!("You are member #{} · {}", m.member_no, role(m.role));
            if m.owner {
                text.push_str(" · the owner");
            }
            if m.standing == 1 {
                text.push_str(&format!(" · silenced until {}", date(m.until)));
            }
            if m.unseen > 0 {
                text.push_str(&format!(
                    " · {} not seen (:notes)",
                    count(m.unseen, "notification", "notifications")
                ));
            }
            text
        }
        None if c.invite_only => {
            let who = if c.members_invite {
                "a member"
            } else {
                "its staff"
            };
            format!("You are not a member. Joining is by invitation: ask {who} for one, or for a link and then  :join <the link's secret>")
        }
        None if c.members_only => {
            "You are not a member.  :join  to read it and take part.".to_string()
        }
        None => "You are not a member.  :join  to post, reply and like.".to_string(),
    };
    for line in wrap(&line, out.width.saturating_sub(2)) {
        out.head(Line::styled(format!("  {line}"), BOLD));
    }
}

fn category_name(w: &Forum, id: u8) -> String {
    let found = w
        .here
        .iter()
        .flat_map(|h| h.categories.iter())
        .find(|c| c.id == id);
    found.map(|c| clean(&c.name)).unwrap_or_default()
}

fn marks(topic: &api::Topic) -> String {
    let mut text = String::new();
    for (on, mark) in [
        (topic.pinned, " [pinned]"),
        (topic.closed, " [closed]"),
        (topic.unlisted, " [unlisted]"),
    ] {
        if on {
            text.push_str(mark);
        }
    }
    text
}

fn community_head(out: &mut Out, w: &Forum, view: &api::CommunityView) {
    let c = &view.community;
    out.head(Line::from(vec![
        Span::styled(format!("{} {}", clean(&c.glyph), clean(&c.name)), HEAD),
        Span::styled(format!("   /{}", clean(&c.slug)), DIM),
    ]));
    if !c.description.is_empty() {
        out.written(&c.description, 2);
    }
    if !view.readable {
        // A community for its members, seen from outside: what it is, how
        // many are in it, and how to join. Nothing of what they wrote.
        out.head(format!("  {}", count(c.members, "member", "members")));
        out.head("  This community is for its members: only they read its topics.");
        standing(out, view);
        return;
    }
    let mut facts = vec![raw(format!(
        "  {} · {} · {} · owner ",
        count(c.members, "member", "members"),
        count(c.topics, "topic", "topics"),
        count(c.posts, "post", "posts")
    ))];
    facts.push(account(&c.owner));
    facts.push(raw(format!(" · since {}", date(c.created))));
    out.head(Line::from(facts));
    out.dim(format!("  Access: {}", access(c)));
    standing(out, view);
    if !view.staff.is_empty() {
        let mut staff = vec![raw("  Staff: ")];
        for m in &view.staff {
            staff.push(account(&m.account));
            staff.push(Span::styled(format!(" ({})  ", role(m.role)), DIM));
        }
        out.head(Line::from(staff));
    }
    if !view.categories.is_empty() {
        out.head("  Categories:");
        for cat in &view.categories {
            let staff = if cat.staff_only { " [staff only]" } else { "" };
            let about = if cat.description.is_empty() {
                String::new()
            } else {
                format!(" — {}", clean(&cat.description))
            };
            out.head(format!(
                "    {:>2}  {} ({}){staff}{about}",
                cat.id,
                clean(&cat.name),
                cat.topics
            ));
        }
    }
    if !view.pinned.is_empty() {
        out.head("  Pinned:");
        for topic in &view.pinned {
            out.head(format!(
                "    #{}  {}{}",
                topic.id,
                clean(&topic.title),
                marks(topic)
            ));
        }
    }
    let Place::Community { category } = w.place else {
        return;
    };
    out.head("");
    out.title(&match category {
        0 => "Topics, latest first".to_string(),
        id => format!("Topics in {}, latest first", category_name(w, id)),
    });
}

fn post_rows(out: &mut Out, w: &Forum, i: usize, post: &api::Post) {
    let mut head = vec![
        Span::styled(format!("#{} ", post.number), BOLD),
        member(&post.author),
    ];
    // A display name is the account's own claim: beside the name, never as one.
    if let Some(display) = w.names.get(&post.author.account).filter(|d| !d.is_empty()) {
        head.push(Span::styled(format!(" ({})", clean(display)), DIM));
    }
    let mut facts = format!(" · {}", ago(post.time));
    if post.reply_to != 0 {
        facts.push_str(&format!(" · reply to #{}", post.reply_to));
    }
    if post.edited != 0 {
        facts.push_str(&format!(" · edited {}", ago(post.edited)));
    }
    if post.hidden {
        facts.push_str(" · hidden by staff");
    }
    if post.deleted {
        facts.push_str(" · deleted");
    }
    if post.likes > 0 {
        facts.push_str(&format!(" · {}", count(post.likes, "like", "likes")));
    }
    if post.liked {
        facts.push_str(" · you like this");
    }
    head.push(Span::styled(facts, DIM));
    out.row(i, head);
    let gone = match (
        post.deleted,
        post.unreadable,
        post.hidden && post.text.is_empty(),
    ) {
        (true, _, _) => Some("(deleted)"),
        (_, true, _) => Some("(this post could not be read)"),
        (_, _, true) => Some("(hidden by staff)"),
        _ => None,
    };
    match gone {
        Some(why) => out.row(i, vec![Span::styled(format!("  {why}"), DIM)]),
        None => {
            for line in wrap(&post.text, out.width.saturating_sub(4)) {
                let mut spans = vec![raw("  ")];
                spans.extend(said(&line, &post.mentions));
                out.row(i, spans);
            }
        }
    }
    out.row(i, Vec::new());
}

fn note(n: &api::Notification) -> Vec<Span<'static>> {
    let did = match n.kind {
        1 => " replied to you in ",
        2 => " mentioned you in ",
        3 => " liked your post in ",
        5 => " (staff) acted on your post in ",
        _ => " did something in ",
    };
    // What is not seen yet is said in a word, not by a colour.
    let mark = if n.seen {
        Span::raw("      ")
    } else {
        Span::styled("● new ", BOLD)
    };
    vec![
        mark,
        member(&n.actor),
        raw(did),
        raw(format!("“{}” #{}", clean(&n.title), n.post)),
        Span::styled(format!(" · topic {} · {}", n.topic, ago(n.time)), DIM),
    ]
}

fn log(l: &api::LogEntry) -> Vec<Span<'static>> {
    let place = format!("topic {} post #{}", l.topic, l.post);
    let (did, target, tail) = match l.kind {
        1 => (" hid a post", false, format!(" ({place})")),
        2 => (" silenced ", true, String::new()),
        3 => (" banned ", true, String::new()),
        4 => (" unbanned ", true, String::new()),
        5 => (" made ", true, format!(" {}", role(l.post as u8))),
        6 => (
            " changed the marks of a topic",
            false,
            format!(" (topic {})", l.topic),
        ),
        7 => (" showed a post again", false, format!(" ({place})")),
        8 => (
            " resolved the flags of a post",
            false,
            format!(" ({place})"),
        ),
        9 => (" ended the silence of ", true, String::new()),
        10 => (" handed the community on to ", true, String::new()),
        _ => (" did something", false, String::new()),
    };
    let mut spans = vec![member(&l.actor), raw(did)];
    if target {
        spans.push(member(&l.target));
    }
    spans.push(raw(tail));
    spans.push(Span::styled(format!(" · {}", ago(l.time)), DIM));
    spans
}

fn row(out: &mut Out, w: &Forum, i: usize, row: &Row) {
    match row {
        Row::Community(c) => {
            let lock = if c.members_only {
                "  [members only]"
            } else {
                ""
            };
            out.row(
                i,
                vec![
                    Span::styled(format!("{} {}", clean(&c.glyph), clean(&c.name)), BOLD),
                    Span::styled(format!("  /{}{lock}", clean(&c.slug)), DIM),
                ],
            );
            let facts = format!(
                "  {} · {} · {}{}",
                count(c.members, "member", "members"),
                count(c.topics, "topic", "topics"),
                count(c.posts, "post", "posts"),
                active(c.last_activity)
            );
            out.row(i, vec![Span::styled(facts, DIM)]);
            if !c.description.is_empty() {
                let about: String = clean(&c.description)
                    .chars()
                    .take(out.width.saturating_sub(5))
                    .collect();
                out.row(i, vec![raw(format!("  {about}"))]);
            }
        }
        Row::Mine(m) => {
            let what = match m.standing {
                3 => format!(
                    "INVITED until {}:  Enter, then :accept or :decline",
                    date(m.until)
                ),
                2 => "banned".to_string(),
                1 => format!("{} · silenced until {}", role(m.role), date(m.until)),
                _ => role(m.role).to_string(),
            };
            let mut spans = vec![
                Span::styled(format!("{} {}", clean(&m.glyph), clean(&m.name)), BOLD),
                Span::styled(format!("  /{}  ", clean(&m.slug)), DIM),
                raw(what),
            ];
            if m.owner {
                spans.push(raw(" · owner"));
            }
            if m.unseen > 0 {
                spans.push(Span::styled(format!(" · {} not seen", m.unseen), BOLD));
            }
            out.row(i, spans);
        }
        Row::Topic(t) => {
            out.row(
                i,
                vec![
                    Span::styled(format!("#{} ", t.id), DIM),
                    Span::styled(clean(&t.title), BOLD),
                    raw(marks(t)),
                ],
            );
            let category = category_name(w, t.category);
            let mut spans = vec![
                raw(if category.is_empty() {
                    "  ".to_string()
                } else {
                    format!("  {category} · ")
                }),
                member(&t.author),
            ];
            spans.push(Span::styled(
                format!(
                    " · {} · {}{}",
                    count(t.replies as u32, "reply", "replies"),
                    count(t.likes, "like", "likes"),
                    active(t.bumped)
                ),
                DIM,
            ));
            if t.replies > 0 {
                spans.push(Span::styled(" · last ", DIM));
                spans.push(member(&t.last_poster));
            }
            let posts = t.replies as u32 + 1;
            match (t.read, posts.saturating_sub(t.read as u32)) {
                (0, _) => spans.push(Span::styled(" · new", BOLD)),
                (_, 0) => {}
                (_, unread) => spans.push(Span::styled(format!(" · {unread} unread"), BOLD)),
            }
            out.row(i, spans);
        }
        Row::Post(post) => post_rows(out, w, i, post),
        Row::Liker(m) => out.row(
            i,
            vec![member(m), Span::styled(format!("  member #{}", m.no), DIM)],
        ),
        Row::Member(m) => {
            let facts = format!(
                "  #{} · {} · {} · {} · {} received",
                m.no,
                role(m.role),
                count(m.topics, "topic", "topics"),
                count(m.posts, "post", "posts"),
                count(m.likes_received, "like", "likes")
            );
            let last = if m.last_post == 0 {
                String::new()
            } else {
                format!(" · last post {}", ago(m.last_post))
            };
            out.row(
                i,
                vec![
                    account(&m.account),
                    Span::styled(format!("{facts}{last}"), DIM),
                ],
            );
        }
        Row::PostRef(r) => out.row(
            i,
            vec![
                raw(format!("“{}” #{}", clean(&r.title), r.post)),
                Span::styled(format!(" · topic {} · {}", r.topic, ago(r.time)), DIM),
            ],
        ),
        Row::Note(n) => out.row(i, note(n)),
        Row::Flag(f) => {
            let reason = match f.reason {
                1 => "spam",
                2 => "off topic",
                3 => "inappropriate",
                _ => "something else",
            };
            let mut spans = vec![
                raw(format!(
                    "“{}” #{} flagged as {reason} by ",
                    clean(&f.title),
                    f.post
                )),
                member(&f.reporter),
            ];
            spans.push(Span::styled(
                format!(" · topic {} · {}", f.topic, ago(f.time)),
                DIM,
            ));
            out.row(i, spans);
        }
        Row::Log(l) => out.row(i, log(l)),
    }
}

/// The heading of a screen, above its rows; and what an empty list says.
fn head(out: &mut Out, w: &Forum) -> &'static str {
    let name = w
        .here
        .as_ref()
        .map(|h| clean(&h.community.name))
        .unwrap_or_default();
    match &w.place {
        Place::Directory => {
            out.title("Communities, largest first");
            "There are no communities yet.  :create <address> <name>  makes one."
        }
        Place::Mine => {
            out.title("Your communities and invitations");
            "You are in no community, and nobody invited you.  1  lists them all."
        }
        Place::Community { .. } => {
            match &w.here {
                Some(view) => community_head(out, w, view),
                None => out.title(&format!("/{}", clean(&w.slug))),
            }
            match w.here.as_ref().is_some_and(|h| !h.readable) {
                true => "",
                false => "No topics yet.  :new <category> <title> | <text>  starts one.",
            }
        }
        Place::Topic { id } => {
            match &w.topic {
                Some(t) => {
                    out.head(Line::from(vec![
                        Span::styled(clean(&t.title), HEAD),
                        raw(marks(t)),
                    ]));
                    let category = category_name(w, t.category);
                    let mut facts = vec![Span::styled(
                        format!(
                            "  {name} · topic {}{} · by ",
                            t.id,
                            if category.is_empty() {
                                String::new()
                            } else {
                                format!(" · {category}")
                            }
                        ),
                        DIM,
                    )];
                    facts.push(member(&t.author));
                    facts.push(Span::styled(
                        format!(
                            " · {} · {} · {}",
                            date(t.created),
                            count(t.replies as u32, "reply", "replies"),
                            count(t.likes, "like", "likes")
                        ),
                        DIM,
                    ));
                    out.head(Line::from(facts));
                }
                None => out.title(&format!("Topic {id}")),
            }
            if w.info.has_previous_page {
                out.dim("  earlier posts:  e");
            }
            out.head("");
            "No posts."
        }
        Place::Likes { post, .. } => {
            out.title(&format!("Who liked post #{post}"));
            "Nobody yet."
        }
        Place::Members => {
            out.title(&format!("Members of {name}, in the order they joined"));
            "No members."
        }
        Place::Member { account: who } => {
            match &w.member {
                Some((m, person)) => {
                    let mut line = vec![account(&m.account)];
                    if !person.display_name.is_empty() {
                        line.push(raw(format!("   {}", clean(&person.display_name))));
                    }
                    out.head(Line::from(line));
                    if !person.bio.is_empty() {
                        out.written(&person.bio, 2);
                    }
                    out.dim(format!(
                        "  {name} · member #{} · {} · {} · {} · {} received",
                        m.no,
                        role(m.role),
                        count(m.topics, "topic", "topics"),
                        count(m.posts, "post", "posts"),
                        count(m.likes_received, "like", "likes")
                    ));
                }
                None => out.head(Line::from(account(who))),
            }
            out.head("");
            out.title("Posts, newest first");
            "No posts."
        }
        Place::Notes => {
            out.title(&format!("Your notifications in {name}, newest first"));
            "Nothing yet."
        }
        Place::Review => {
            out.title(&format!("Review queue of {name}: the open flags"));
            "No open flags."
        }
        Place::Log => {
            out.title(&format!("Staff log of {name}, newest first"));
            "Nothing yet."
        }
    }
}

pub fn forum(frame: &mut ratatui::Frame, w: &mut Forum) {
    let area = frame.area();
    let (width, height) = (area.width as usize, area.height as usize);
    if height < 3 {
        return;
    }
    // Below what scrolls: what was said last (a refusal, a receipt, a link:
    // whole, on as many lines as it needs, up to four) and the command line.
    let mut message = wrap(&w.message, width.saturating_sub(2));
    message.truncate(4.min(height - 2));
    let body = height - 1 - message.len();
    let mut out = Out {
        lines: Vec::new(),
        of: Vec::new(),
        width,
        selected: w.selected,
    };
    if w.help {
        out.title("Forum: the keys, and the commands of the command line (:)");
        out.head("  ↑↓ a row · Enter open it · Esc back · m more · 1 directory · 2 yours · n notifications · q leave");
        out.head("  In a topic: l like or take back · r reply · e earlier posts · G the latest");
        for line in HELP {
            out.head(*line);
        }
        w.top = w.top.min(out.lines.len().saturating_sub(1));
    } else {
        let empty = head(&mut out, w);
        for (i, each) in w.rows.iter().enumerate() {
            row(&mut out, w, i, each);
        }
        if !w.loaded {
            out.dim("  …");
        } else if w.rows.is_empty() && !empty.is_empty() {
            out.dim(format!("  {empty}"));
        } else if w.info.has_next_page {
            out.dim("  there is more:  m");
        }
        // The screen follows the selection: all of its row is shown where
        // it fits, and the heading with the first row.
        let first = out.of.iter().position(|of| *of == Some(w.selected));
        let last = out.of.iter().rposition(|of| *of == Some(w.selected));
        match (first, last) {
            (Some(first), Some(last)) if w.selected > 0 => {
                if last >= w.top + body {
                    w.top = last + 1 - body;
                }
                w.top = w.top.min(first);
            }
            _ => w.top = 0,
        }
    }
    for (y, of) in out.of.iter().enumerate().skip(w.top).take(body) {
        if let Some(row) = of {
            term::hit(
                Rect::new(area.x, area.y + (y - w.top) as u16, area.width, 1),
                format!("row:{row}"),
            );
        }
    }
    let mut lines: Vec<Line> = out.lines.into_iter().skip(w.top).take(body).collect();
    lines.resize(body, Line::default());
    let colour = Style::new().fg(if w.failed {
        Color::LightRed
    } else {
        Color::Green
    });
    lines.extend(
        message
            .into_iter()
            .map(|line| Line::styled(format!("  {line}"), colour)),
    );
    if let Some(input) = &w.input {
        // The end of what is typed is what is seen, however long it is.
        let typed: Vec<char> = input.chars().collect();
        let shown: String = typed[typed.len().saturating_sub(width.saturating_sub(2))..]
            .iter()
            .collect();
        frame.set_cursor_position((
            area.x + 1 + shown.chars().count() as u16,
            area.y + height as u16 - 1,
        ));
        lines.push(Line::from(format!(":{shown}")));
    }
    frame.render_widget(Paragraph::new(lines), area);
}
