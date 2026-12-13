//! What is shown, as lines of text: a function of [`Screenful`] and the
//! size, and of nothing else. The tests draw it without a host.
//!
//! NO COLOUR IS CHOSEN HERE: every cell is the terminal's own foreground
//! on its own background; what stands out is bold, dim or reversed.
//!
//! WHAT ANOTHER ACCOUNT WROTE IS DRAWN AS THE CHARACTERS IT IS: control
//! characters are taken out of everything the plugin answers ([`clean`]),
//! so nothing a stranger sends can move the cursor or set a colour.

use crate::{api, Mode, Screenful, Thread};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

type Lines = Vec<Line<'static>>;

fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}
fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}
fn reversed() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}

fn plain(text: impl Into<String>) -> Line<'static> {
    Line::from(text.into())
}
fn styled(text: impl Into<String>, style: Style) -> Line<'static> {
    Line::from(Span::styled(text.into(), style))
}

/// How many cells a text takes.
pub fn width(text: &str) -> usize {
    Span::raw(text).width()
}

/// A text of the plugin's as it may be drawn: no control character (a
/// line break stays where `lines` says so, and is a space otherwise).
pub fn clean(text: &str, lines: bool) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\n' if lines => Some('\n'),
            '\n' | '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// An account, as it is always written.
pub fn account(name: &str) -> String {
    format!("@{}", clean(name, false))
}

/// The text cut to `cols` cells, with an ellipsis where something was cut.
pub fn cut(text: &str, cols: usize) -> String {
    if width(text) <= cols {
        return text.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        if width(&out) + width(c.encode_utf8(&mut [0; 4])) + 1 > cols {
            break;
        }
        out.push(c);
    }
    if cols > 0 {
        out.push('…');
    }
    out
}

/// The text in lines of at most `cols` cells, broken at spaces (a word
/// longer than a line is broken where the line ends).
pub fn wrap(text: &str, cols: usize) -> Vec<String> {
    let cols = cols.max(1);
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let mut word = word.to_string();
            loop {
                let gap = usize::from(!line.is_empty());
                if width(&line) + gap + width(&word) <= cols {
                    if gap == 1 {
                        line.push(' ');
                    }
                    line.push_str(&word);
                    break;
                }
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                    continue;
                }
                // The word alone is longer than a line.
                let (mut head, mut rest) = (String::new(), String::new());
                for c in word.chars() {
                    if rest.is_empty()
                        && (head.is_empty()
                            || width(&head) + width(c.encode_utf8(&mut [0; 4])) <= cols)
                    {
                        head.push(c);
                    } else {
                        rest.push(c);
                    }
                }
                out.push(head);
                word = rest;
                if word.is_empty() {
                    break;
                }
            }
        }
        out.push(line);
    }
    out
}

fn wrapped(text: &str, cols: usize, style: Style) -> Lines {
    wrap(text, cols)
        .into_iter()
        .map(|line| styled(line, style))
        .collect()
}

// ------------------------------------------------------------------ time
// (UTC: a view has no time zone of its own. The help says so.)

const DAY_MS: u64 = 86_400_000;
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// (year, month 1 to 12, day) of a moment.
fn date(ms: u64) -> (i64, usize, i64) {
    let z = (ms / DAY_MS) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month as usize, day)
}

/// "14:05"
pub fn clock(ms: u64) -> String {
    let rest = ms % DAY_MS;
    format!("{:02}:{:02}", rest / 3_600_000, rest / 60_000 % 60)
}

/// "Today", "Yesterday", then "3 December 2026".
pub fn day_name(ms: u64, now: u64) -> String {
    match (now / DAY_MS).checked_sub(ms / DAY_MS) {
        Some(0) => "Today".to_string(),
        Some(1) => "Yesterday".to_string(),
        _ => {
            let (year, month, day) = date(ms);
            format!("{day} {} {year}", MONTHS[month - 1])
        }
    }
}

/// A conversation's last line in the list: the time today, "Yesterday", then the date ("3 Dec").
pub fn list_time(ms: u64, now: u64) -> String {
    if ms == 0 {
        return String::new();
    }
    match (now / DAY_MS).checked_sub(ms / DAY_MS) {
        Some(0) => clock(ms),
        Some(1) => "Yesterday".to_string(),
        _ => {
            let (_, month, day) = date(ms);
            format!("{day} {}", &MONTHS[month - 1][..3])
        }
    }
}

/// How long a call was: "45 s", "3 min 12 s", "1 h 4 min".
pub fn lasted(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min {} s", s / 60, s % 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// "812 B", "14 KB", "1.2 MB" (1 KB = 1024 bytes).
pub fn size_of(bytes: u32) -> String {
    match bytes {
        b if b < 1024 => format!("{b} B"),
        b if b < 1024 * 1024 => format!("{} KB", (b + 512) / 1024),
        b => format!("{:.1} MB", f64::from(b) / (1024.0 * 1024.0)),
    }
}

// ----------------------------------------------------------- the words
// (The page's own, packages/user/Chat/ui/src: one app says a thing one way.)

/// Who a conversation is with: an account as an account, a group by its title.
pub fn title_of(group: bool, peer: Option<&str>, title: &str) -> String {
    match peer {
        Some(peer) if !group && (title == peer || title.is_empty()) => account(peer),
        _ => clean(title, false),
    }
}

/// How far a message of the user's own got (the page's `STATE_WORDS`).
pub fn state_said(line: &api::MessageLine) -> String {
    let note = clean(&line.note, false);
    let word = match line.state.as_str() {
        api::state::SENDING => "Sending",
        api::state::WAITING => "Waiting",
        api::state::SENT => "Sent",
        api::state::DELIVERED => "Delivered",
        api::state::READ => "Read",
        api::state::FAILED => "Not sent",
        other => other,
    };
    let waiting = line.state == api::state::WAITING;
    // (What waits for somebody to sign in says so itself: "Waiting for @name to sign in. ...")
    if waiting && note.starts_with("Waiting") {
        note
    } else if (waiting || line.state == api::state::FAILED) && !note.is_empty() {
        format!("{word}: {note}")
    } else {
        word.to_string()
    }
}

/// What a call's line says: what became of it for this account, and of one that was answered how long it was.
pub fn call_said(line: &api::MessageLine) -> String {
    let (kind, secs) = line.text.split_once(' ').unwrap_or((&line.text, ""));
    let (call, capital) = if kind == "video" {
        ("video call", "Video call")
    } else {
        ("call", "Call")
    };
    match line.note.as_str() {
        api::call_note::ANSWERED => format!("{capital}, {}", lasted(secs.parse().unwrap_or(0))),
        api::call_note::MISSED => format!("Missed {call}"),
        api::call_note::DECLINED => format!("Declined {call}"),
        api::call_note::NO_ANSWER => format!("No answer to your {call}"),
        api::call_note::BUSY => format!("Busy: your {call} was not taken"),
        api::call_note::CANCELLED => format!("Cancelled {call}"),
        _ => capital.to_string(),
    }
}

/// "@a", "@a and @b", "@a, @b and @c"
fn accounts(names: &[&str]) -> String {
    let mut out = String::new();
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            out.push_str(if i + 1 == names.len() { " and " } else { ", " });
        }
        out.push_str(&account(name));
    }
    out
}

/// A line of the conversation's own: a call, a change of a group, changed safety info.
pub fn system_said(line: &api::MessageLine) -> String {
    let who = if line.mine {
        "You".to_string()
    } else {
        account(&line.from)
    };
    let text = clean(&line.text, false);
    let names: Vec<&str> = text
        .split([' ', ','])
        .filter(|name| !name.is_empty())
        .collect();
    match (line.kind.as_str(), line.note.as_str()) {
        (api::kind::CALL, _) => call_said(line),
        (api::kind::SAFETY, _) => format!("The safety info of {} changed", account(&line.from)),
        (_, api::group_note::CREATED) => format!("{who} created the group “{text}”"),
        (_, api::group_note::RENAMED) => format!("{who} named the group “{text}”"),
        (_, api::group_note::ADDED) => format!("{who} added {}", accounts(&names)),
        (_, api::group_note::REMOVED) => format!("{who} removed {}", accounts(&names)),
        (_, api::group_note::LEFT) => format!("{who} left the group"),
        (_, api::group_note::PICTURE) if text.is_empty() => {
            format!("{who} removed the group’s picture")
        }
        (_, api::group_note::PICTURE) => format!("{who} changed the group’s picture"),
        _ => text,
    }
}

/// What stands between the account and its messages: a title and what to do, or none where Chat is open.
pub fn gate(shown: &Screenful) -> Option<(String, Vec<String>)> {
    let who = account(&shown.status.user);
    let again = "Press r to try again.".to_string();
    if !shown.opened && shown.trouble.is_empty() {
        return Some(("Opening Chat…".to_string(), Vec::new()));
    }
    if !shown.trouble.is_empty() {
        return Some((
            "Chat could not start".to_string(),
            vec![shown.trouble.clone(), again],
        ));
    }
    if shown.status.user.is_empty() {
        return Some((
            "Sign in to use Chat".to_string(),
            vec![
                "Messages are sealed to your account, so Chat needs to know whose they are."
                    .to_string(),
                "Press s to sign in.".to_string(),
            ],
        ));
    }
    Some(match shown.status.keys.as_str() {
        api::keys::READY => return None,
        api::keys::PENDING => (
            "Getting your account ready".to_string(),
            vec![format!("The network is being told how to seal messages to {who}. This takes a moment after you sign in."), "Press r to look again.".to_string()],
        ),
        api::keys::LOCKED => (
            "Unlock your vault to read your messages".to_string(),
            vec![
                format!("Your messages are sealed to keys that only your vault has, and the vault of {who} is locked on this device."),
                "A terminal has those keys when it was signed in through the browser, with your passkey. Signed in from a key file it has none of them: sign out, then sign in again through the browser.".to_string(),
                format!("If it was signed in through the browser, its vault only needs its passphrase: leave Chat and run clpsi key unlock {}.", clean(&shown.status.user, false)),
                again,
            ],
        ),
        api::keys::OTHER_PASSKEY => (
            "This device used a different passkey".to_string(),
            vec![
                format!("The keys people seal messages to for {who} were made with another passkey than the one this device signed in with. This device cannot open those messages, and Chat shows nothing here rather than something that would not be yours."),
                "Sign in on this device with the passkey your account was set up with. Nothing is changed on the network from here.".to_string(),
                again,
            ],
        ),
        api::keys::APART => (
            "Your vault cannot be reached from here".to_string(),
            vec!["Your messages are opened by your vault, and your keys are never copied out of it. Chat cannot open your messages here as it is set up.".to_string(), again],
        ),
        _ => ("Chat could not start".to_string(), vec!["Chat did not open on this device.".to_string(), again]),
    })
}

/// What this view leaves to the page, and its keys.
pub const HELP: &[&str] = &[
    "Chat in a terminal: your conversations, reading them, writing text.",
    "",
    "The list:  Up/Down or j/k move   Enter open   n new message   r read again   q or Esc leave",
    "A request:  a accept   d delete",
    "A conversation:  type, Enter sends   PgUp/PgDn or Up/Down scroll   Ctrl+R read again   Esc back",
    "",
    "Not in a terminal, use Chat in the browser for these:",
    "- Calls. A terminal has no camera and no microphone: a call that comes in is shown as a line, and is answered in the browser.",
    "- Pictures and files: a picture is shown as [picture], a file by its name. None can be opened or sent from here.",
    "- Groups: you read and write in the ones you are in. Making one, its members, its name and its picture are in the browser.",
    "- Rooms.",
    "- Replying to one message, reactions of your own, deleting a message, trying a failed one again, safety info.",
    "- A direct connection to somebody's device: from a terminal everything goes through the chain's mailbox, sealed.",
    "",
    "Times are UTC.",
];

// ------------------------------------------------------------ the parts

/// Which rows of the middle are shown where it is longer than its room.
enum Focus {
    Top,
    /// This row is on the screen.
    Row(usize),
    /// The end, less this many rows.
    FromEnd(usize),
    /// This many rows down from the top.
    FromTop(usize),
}

struct Parts {
    top: Lines,
    body: Lines,
    bottom: Lines,
    focus: Focus,
}

impl Parts {
    fn room(&self, rows: usize) -> usize {
        rows.saturating_sub(self.top.len() + self.bottom.len())
    }
}

/// The calls that ring here and who knocked: said on every screen, since nothing else of them is in a terminal.
fn notices(shown: &Screenful, cols: usize) -> Lines {
    let mut out = Lines::new();
    for call in shown
        .calls
        .iter()
        .filter(|call| call.state == api::call_state::RINGING_IN)
    {
        let whose = shown
            .lines
            .iter()
            .find(|line| line.conv == call.conv && call.group)
            .map(|line| format!(" in {}", clean(&line.title, false)))
            .unwrap_or_default();
        out.extend(wrapped(
            &format!(
                "{} is calling{whose}: answer in the browser",
                account(&call.from)
            ),
            cols,
            bold(),
        ));
    }
    for from in &shown.knocks {
        out.extend(wrapped(
            &format!("{} wants to write to you.", account(from)),
            cols,
            bold(),
        ));
    }
    out
}

fn message_lines(shown: &Screenful, cols: usize) -> Lines {
    if shown.message.is_empty() {
        return vec![plain("")];
    }
    wrapped(
        &shown.message,
        cols,
        if shown.failed { bold() } else { dim() },
    )
}

fn head(title: String, aside: String, cols: usize) -> Line<'static> {
    let title = cut(&title, cols);
    let room = cols.saturating_sub(width(&title) + 2);
    let mut spans = vec![Span::styled(title, bold())];
    if !aside.is_empty() && room > 3 {
        spans.push(Span::styled(format!("  {}", cut(&aside, room)), dim()));
    }
    Line::from(spans)
}

fn gate_parts(title: String, said: Vec<String>, cols: usize) -> Parts {
    let mut body = vec![styled(title, bold()), plain("")];
    for paragraph in said {
        body.extend(wrapped(&paragraph, cols, Style::new()));
        body.push(plain(""));
    }
    Parts {
        top: vec![head("Chat".to_string(), String::new(), cols), plain("")],
        body,
        bottom: Vec::new(),
        focus: Focus::Top,
    }
}

fn list_parts(shown: &Screenful, cols: usize) -> Parts {
    let unread: u32 = shown
        .lines
        .iter()
        .filter(|line| !line.request)
        .map(|line| line.unread)
        .sum();
    let aside = if unread > 0 {
        format!("{}   {unread} unread", account(&shown.status.user))
    } else {
        account(&shown.status.user)
    };
    let mut top = vec![head("Chat".to_string(), aside, cols)];
    top.extend(notices(shown, cols));
    top.push(plain(""));

    let mut body = Lines::new();
    let mut focus = Focus::Top;
    let requests = shown.lines.iter().filter(|line| line.request).count();
    if requests > 0 {
        body.push(styled(format!("Requests {requests}"), bold()));
        body.extend(wrapped(
            "From people who are not in your contacts. They are not told whether you read this.",
            cols,
            dim(),
        ));
    }
    // (A narrow terminal gives the names less, so that some of the last line is always seen.)
    // (A third of it: an account name of ten characters is whole at 40 columns.)
    let names = (cols / 3).clamp(8, 18);
    for (n, line) in shown.lines.iter().enumerate() {
        if requests > 0 && n == requests {
            body.push(plain(""));
            body.push(styled("Chats", bold()));
        }
        let title = title_of(line.group, line.peer.as_deref(), &line.title);
        let from = match line.last_from.as_deref() {
            Some(from) if from == shown.status.user => "You: ".to_string(),
            Some(from) if line.group => format!("{}: ", account(from)),
            _ => String::new(),
        };
        let marks = format!(
            "{}{}",
            if line.safety_changed {
                "[safety info changed] "
            } else {
                ""
            },
            if line.waiting { "[waiting] " } else { "" }
        );
        let mut end = list_time(line.last_at_ms, shown.now_ms);
        if line.request {
            end = format!("{end} request");
        } else if line.unread > 0 {
            end = format!(
                "{end} ({})",
                if line.unread > 99 {
                    "99+".to_string()
                } else {
                    line.unread.to_string()
                }
            );
        }
        let end = end.trim().to_string();
        let room = cols.saturating_sub(width(&end) + 1);
        let title = cut(&title, names);
        let pad = " ".repeat(names.saturating_sub(width(&title)));
        let text = cut(
            &format!(
                "{} {title}{pad} {marks}{from}{}",
                if n == shown.selected { ">" } else { " " },
                clean(&line.last_text, false)
            ),
            room,
        );
        let gap = " ".repeat(room.saturating_sub(width(&text)) + 1);
        let mut style = if line.unread > 0 || line.request {
            bold()
        } else {
            Style::new()
        };
        if n == shown.selected {
            style = style.add_modifier(Modifier::REVERSED);
            focus = Focus::Row(body.len());
        }
        body.push(styled(format!("{text}{gap}{end}"), style));
    }
    if shown.lines.is_empty() {
        body.extend(wrapped(
            "No conversations yet. Start one with n: new message.",
            cols,
            dim(),
        ));
    }
    if shown.more.is_some() {
        body.push(styled("Down: earlier conversations", dim()));
    }
    Parts {
        top,
        body,
        bottom: message_lines(shown, cols),
        focus,
    }
}

fn is_picture(mime: &str) -> bool {
    mime.starts_with("image/")
}

/// The thread, oldest first, as lines.
pub fn thread_lines(shown: &Screenful, thread: &Thread, cols: usize) -> Lines {
    let mut out = Lines::new();
    if thread.earlier.is_some() {
        out.push(styled("PgUp: earlier messages", dim()));
    }
    let mut day = u64::MAX;
    for line in &thread.messages {
        if line.sent_ms / DAY_MS != day {
            day = line.sent_ms / DAY_MS;
            out.push(styled(
                format!("── {} ──", day_name(line.sent_ms, shown.now_ms)),
                dim(),
            ));
        }
        let time = clock(line.sent_ms);
        if line.kind != api::kind::TEXT {
            out.extend(wrapped(
                &format!("{}  {time}", system_said(line)),
                cols,
                dim(),
            ));
            continue;
        }
        let who = if line.mine {
            "You".to_string()
        } else {
            account(&line.from)
        };
        let state = if line.mine {
            state_said(line)
        } else {
            String::new()
        };
        let short = state.is_empty() || width(&who) + width(&time) + width(&state) + 5 <= cols;
        let mut spans = vec![
            Span::styled(cut(&who, cols.saturating_sub(7)), bold()),
            Span::styled(format!("  {time}"), dim()),
        ];
        if short && !state.is_empty() {
            spans.push(Span::styled(format!(" · {state}"), dim()));
        }
        out.push(Line::from(spans));
        if !short {
            out.extend(wrapped(&state, cols, dim()));
        }
        if line.reply_to.is_some() {
            let quoted = line
                .reply_preview
                .as_deref()
                .map_or("A message".to_string(), |text| clean(text, false));
            out.push(styled(cut(&format!("│ {quoted}"), cols), dim()));
        }
        if !line.text.is_empty() {
            out.extend(wrap(&clean(&line.text, true), cols).into_iter().map(plain));
        }
        // (Of a request the text only: what is attached is neither shown nor asked for before it is accepted.)
        if !thread.info.request {
            for file in &line.attachments {
                out.push(plain(if is_picture(&file.mime) {
                    "[picture]".to_string()
                } else {
                    cut(
                        &format!(
                            "[file: {}, {}]",
                            clean(&file.name, false),
                            size_of(file.size)
                        ),
                        cols,
                    )
                }));
            }
        }
        if !line.reactions.is_empty() {
            let said: Vec<String> = line
                .reactions
                .iter()
                .map(|reaction| {
                    let by: Vec<String> = reaction
                        .by
                        .iter()
                        .map(|by| {
                            if *by == shown.status.user {
                                "You".to_string()
                            } else {
                                account(by)
                            }
                        })
                        .collect();
                    format!("{} {}", clean(&reaction.emoji, false), by.join(", "))
                })
                .collect();
            out.extend(wrapped(&said.join("   "), cols, dim()));
        }
    }
    if thread.messages.is_empty() {
        out.push(styled("No messages yet.", dim()));
    }
    out
}

/// Whether something can be written in the conversation.
pub fn writable(info: &api::ConvInfo) -> bool {
    !info.request && !info.left
}

fn thread_parts(shown: &Screenful, thread: &Thread, cols: usize) -> Parts {
    let info = &thread.info;
    let user = shown.status.user.as_str();
    let peer = info
        .members
        .iter()
        .find(|member| member.account != user)
        .map(|member| member.account.as_str());
    let notes = !info.group && info.members.iter().all(|member| member.account == user);
    let title = if notes {
        clean(&info.title, false)
    } else {
        title_of(
            info.group,
            if info.group { None } else { peer },
            &info.title,
        )
    };
    let mut aside: Vec<String> = Vec::new();
    if info.group {
        aside.push(format!("{} members", info.members.len()));
    }
    if info.request {
        aside.push("request".to_string());
    }
    // (How what is written here travels, where the plugin says it is not by the chain: the page's word.)
    if info.direct {
        aside.push("Direct".to_string());
    }
    let mut top = vec![head(title, aside.join(" · "), cols)];
    top.extend(notices(shown, cols));
    top.push(plain(""));

    let mut bottom = Lines::new();
    let mut banner = |text: &str| bottom.extend(wrapped(text, cols, dim()));
    if info.safety_changed {
        banner("Safety info changed.");
    }
    if info.call_on && !info.left {
        banner("A call is on in this group: join it in the browser.");
    }
    if info.request {
        banner(&format!("{} is not in your contacts. Accept to answer and to see what is attached; they are not told whether you read this.", peer.map_or("Somebody".to_string(), account)));
        banner("a: Accept   d: Delete");
    } else if info.left {
        banner("You are no longer in this group. What was said while you were is kept here.");
    } else if notes {
        banner(
            "Notes to self: only you read these. They are kept on this device and sent to nobody.",
        );
    } else if info.group && info.members.len() == 1 {
        banner("Only you are in this group. What you write is kept on this device; people you add later see what is written after they join.");
    }
    if !thread.typing.is_empty() {
        let who: Vec<&str> = thread.typing.iter().map(String::as_str).collect();
        banner(&format!(
            "{} {} typing…",
            accounts(&who),
            if who.len() == 1 { "is" } else { "are" }
        ));
    }
    if writable(info) {
        // (The end of what is typed is what is seen.)
        let room = cols.saturating_sub(3).max(1);
        let typed: Vec<char> = clean(&thread.input, false).chars().collect();
        let mut tail = String::new();
        for c in typed.iter().rev() {
            if width(&tail) + width(c.encode_utf8(&mut [0; 4])) > room {
                break;
            }
            tail.insert(0, *c);
        }
        bottom.push(Line::from(vec![
            Span::styled("> ", bold()),
            Span::raw(format!("{tail}_")),
        ]));
    }
    bottom.extend(message_lines(shown, cols));
    Parts {
        top,
        body: thread_lines(shown, thread, cols),
        bottom,
        focus: Focus::FromEnd(thread.up),
    }
}

fn new_parts(
    shown: &Screenful,
    typed: &str,
    people: &[api::Person],
    at: usize,
    asked: bool,
    cols: usize,
) -> Parts {
    let top = vec![
        head("New message".to_string(), account(&shown.status.user), cols),
        plain(""),
        Line::from(vec![
            Span::styled("To: ", bold()),
            Span::raw(format!(
                "{}_",
                cut(&clean(typed, false), cols.saturating_sub(6))
            )),
        ]),
        plain(""),
    ];
    let mut body = Lines::new();
    let mut focus = Focus::Top;
    let rows: Vec<&api::Person> = people
        .iter()
        .filter(|person| person.state != api::person::NO_ACCOUNT)
        .collect();
    for (n, person) in rows.iter().enumerate() {
        let words = if person.me {
            api::NOTES_TITLE.to_string()
        } else if person.nickname.is_empty() {
            clean(&person.name, false)
        } else {
            clean(&person.nickname, false)
        };
        let text = format!(
            "{} {}{}",
            if n == at { ">" } else { " " },
            account(&person.account),
            if words.is_empty() {
                String::new()
            } else {
                format!("  {words}")
            }
        );
        if n == at {
            focus = Focus::Row(body.len());
        }
        body.push(styled(
            cut(&text, cols),
            if n == at { reversed() } else { Style::new() },
        ));
        if person.me {
            body.push(styled("  For you alone, kept on this device", dim()));
        } else if person.state == api::person::NO_KEY {
            body.extend(wrapped(&format!("Waiting for {} to sign in: until then nothing can be sealed to them. You can write now: the message waits on this device and is sent when they do.", account(&person.account)), cols.saturating_sub(2), dim()).into_iter().map(|line| {
                let mut spans = vec![Span::raw("  ")];
                spans.extend(line.spans);
                Line::from(spans)
            }));
        }
    }
    let typed = clean(typed.trim(), false);
    if let Some(gone) = people
        .iter()
        .find(|person| person.state == api::person::NO_ACCOUNT)
    {
        body.extend(wrapped(&format!("No such account: nobody on this network has the account name “{}”. Check the spelling; an account name is typed exactly.", clean(&gone.account, false)), cols, Style::new()));
    } else if asked && rows.is_empty() && !typed.is_empty() {
        body.extend(wrapped(
            &format!("\"{typed}\" cannot be an account name, and nobody you talk to matches it."),
            cols,
            Style::new(),
        ));
    } else if typed.is_empty() && rows.is_empty() {
        body.extend(wrapped("Type the account name of the person.", cols, dim()));
    }
    Parts {
        top,
        body,
        bottom: message_lines(shown, cols),
        focus,
    }
}

fn parts(shown: &Screenful, cols: usize) -> Parts {
    if shown.help {
        let mut body = Lines::new();
        for line in HELP {
            body.extend(wrapped(line, cols, Style::new()));
        }
        return Parts {
            top: vec![
                head("Chat".to_string(), "help".to_string(), cols),
                plain(""),
            ],
            body,
            bottom: Vec::new(),
            focus: Focus::FromTop(shown.help_up),
        };
    }
    if let Some((title, said)) = gate(shown) {
        return gate_parts(title, said, cols);
    }
    match &shown.mode {
        Mode::List => list_parts(shown, cols),
        Mode::Thread(thread) => thread_parts(shown, thread, cols),
        Mode::New {
            typed,
            people,
            at,
            asked,
        } => new_parts(shown, typed, people, *at, *asked, cols),
    }
}

/// How far the middle of what is shown can be scrolled up from its end.
pub fn max_up(shown: &Screenful, cols: u16, rows: u16) -> usize {
    let parts = parts(shown, cols as usize);
    parts.body.len().saturating_sub(parts.room(rows as usize))
}

/// How many rows the middle of what is shown has.
pub fn room(shown: &Screenful, cols: u16, rows: u16) -> usize {
    parts(shown, cols as usize).room(rows as usize)
}

/// What is shown: the whole view, `rows` lines at most.
pub fn draw(shown: &Screenful, cols: u16, rows: u16) -> Lines {
    let rows = rows as usize;
    let parts = parts(shown, cols as usize);
    let room = parts.room(rows);
    let over = parts.body.len().saturating_sub(room);
    let first = match parts.focus {
        Focus::Top => 0,
        Focus::FromTop(down) => down.min(over),
        Focus::FromEnd(up) => over.saturating_sub(up),
        Focus::Row(row) => (row + 1).saturating_sub(room).min(over),
    };
    let mut out = parts.top;
    out.extend(parts.body.into_iter().skip(first).take(room));
    while out.len() + parts.bottom.len() < rows {
        out.push(plain(""));
    }
    out.extend(parts.bottom);
    out.truncate(rows);
    out
}
