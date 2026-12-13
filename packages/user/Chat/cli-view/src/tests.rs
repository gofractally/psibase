//! The view against a plugin of the tests' own: what [`act`] does with
//! keys and events, and what the screen then says, drawn into a ratatui
//! buffer at 80x24 and at 40x20.

use super::*;
use psibase_client_plugin::{Edge, PageInfo};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::widgets::Widget;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// 12 December 2026, 14:05 UTC.
const NOW: u64 = 1_797_084_300_000;
const MIN: u64 = 60_000;

fn id(n: u8) -> String {
    format!("{n:02x}").repeat(16)
}
const ALICE: u8 = 1;
const CLIMBING: u8 = 2;
const NOTES: u8 = 3;
const MALLORY: u8 = 4;
const BOB: u8 = 5;

/// Chat's plugin, as far as the view asks it: what it has, and what it was asked.
#[derive(Default)]
struct Fake {
    status: RefCell<api::Status>,
    open_fails: RefCell<Option<pcp::Error>>,
    send_fails: RefCell<Option<pcp::Error>>,
    lines: RefCell<Vec<api::ConvLine>>,
    infos: RefCell<BTreeMap<String, api::ConvInfo>>,
    messages: RefCell<BTreeMap<String, Vec<api::MessageLine>>>,
    /// The accounts the network has, and whether each published its key roots.
    accounts: Vec<(&'static str, &'static str)>,
    knocks: RefCell<Vec<String>>,
    calls: RefCell<Vec<api::CallInfo>>,
    asked: RefCell<Vec<String>>,
}

impl Fake {
    fn note(&self, what: impl Into<String>) {
        self.asked.borrow_mut().push(what.into());
    }
    fn asked(&self, what: &str) -> usize {
        self.asked
            .borrow()
            .iter()
            .filter(|asked| asked.as_str() == what)
            .count()
    }
    fn page<T: Clone>(all: &[T], page: &Page, cursor: impl Fn(&T) -> String) -> Connection<T> {
        let (n, front) = page.size().unwrap();
        let (from, to) = if front {
            let from = page.after.as_ref().map_or(0, |after| {
                all.iter()
                    .position(|row| cursor(row) == *after)
                    .map_or(all.len(), |at| at + 1)
            });
            (from, (from + n).min(all.len()))
        } else {
            let to = page.before.as_ref().map_or(all.len(), |before| {
                all.iter()
                    .position(|row| cursor(row) == *before)
                    .unwrap_or(0)
            });
            (to.saturating_sub(n), to)
        };
        let edges: Vec<Edge<T>> = all[from..to]
            .iter()
            .map(|row| Edge {
                node: row.clone(),
                cursor: cursor(row),
            })
            .collect();
        let page_info = PageInfo {
            has_next_page: to < all.len(),
            has_previous_page: from > 0,
            start_cursor: edges
                .first()
                .map_or(String::new(), |edge| edge.cursor.clone()),
            end_cursor: edges
                .last()
                .map_or(String::new(), |edge| edge.cursor.clone()),
        };
        Connection {
            edges,
            page_info,
            block: 0,
        }
    }
}

impl Plugin for Fake {
    async fn open(&self) -> Result<api::Status> {
        self.note("open");
        match self.open_fails.borrow().clone() {
            Some(error) => Err(error),
            None => Ok(self.status.borrow().clone()),
        }
    }
    async fn status(&self) -> Result<api::Status> {
        Ok(self.status.borrow().clone())
    }
    async fn sync(&self) -> Result<u32> {
        self.note("sync");
        Ok(1)
    }
    async fn conversations(&self, page: Page) -> Result<Connection<api::ConvLine>> {
        self.note("conversations");
        Ok(Fake::page(&self.lines.borrow(), &page, |line| {
            line.conv.clone()
        }))
    }
    async fn conversation(&self, conv: String) -> Result<api::ConvInfo> {
        self.infos
            .borrow()
            .get(&conv)
            .cloned()
            .ok_or_else(|| pcp::Error::new("there is no such conversation"))
    }
    async fn messages(&self, conv: String, page: Page) -> Result<Connection<api::MessageLine>> {
        self.note(format!(
            "messages {}",
            if page.before.is_some() {
                "before"
            } else {
                "last"
            }
        ));
        Ok(Fake::page(
            self.messages
                .borrow()
                .get(&conv)
                .map_or(&[][..], Vec::as_slice),
            &page,
            |line| line.id.clone(),
        ))
    }
    async fn send_text(&self, conv: String, text: String) -> Result<String> {
        self.note(format!("send_text {text}"));
        if let Some(error) = self.send_fails.borrow().clone() {
            return Err(error);
        }
        let mut messages = self.messages.borrow_mut();
        let thread = messages.entry(conv).or_default();
        let new = format!("{:032x}", 0xf000 + thread.len());
        thread.push(api::MessageLine {
            id: new.clone(),
            from: "dana".into(),
            mine: true,
            sent_ms: NOW,
            kind: api::kind::TEXT.into(),
            text,
            state: api::state::SENT.into(),
            ..Default::default()
        });
        Ok(new)
    }
    async fn mark_read(&self, conv: String) -> Result<()> {
        self.note(format!("mark_read {}", &conv[..2]));
        Ok(())
    }
    async fn set_draft(&self, conv: String, text: String) -> Result<()> {
        self.note(format!("set_draft {text}"));
        self.infos.borrow_mut().get_mut(&conv).unwrap().draft = text;
        Ok(())
    }
    async fn open_dm(&self, account: String) -> Result<String> {
        self.note(format!("open_dm {account}"));
        let conv = self
            .infos
            .borrow()
            .iter()
            .find(|(_, info)| {
                !info.group && info.members.iter().any(|member| member.account == account)
            })
            .map(|(conv, _)| conv.clone());
        conv.ok_or_else(|| pcp::Error::new(format!("there is no account named {account}")))
    }
    async fn accept_request(&self, conv: String) -> Result<()> {
        self.note(format!("accept_request {}", &conv[..2]));
        self.infos.borrow_mut().get_mut(&conv).unwrap().request = false;
        self.lines
            .borrow_mut()
            .iter_mut()
            .filter(|line| line.conv == conv)
            .for_each(|line| line.request = false);
        Ok(())
    }
    async fn decline_request(&self, conv: String) -> Result<()> {
        self.note(format!("decline_request {}", &conv[..2]));
        self.lines.borrow_mut().retain(|line| line.conv != conv);
        Ok(())
    }
    /// As the plugin's: the user first, the accounts talked to whose name
    /// contains the filter, and the account of exactly that name whatever
    /// it is; nothing for what cannot be an account's name.
    async fn people(&self, filter: String) -> Result<Vec<api::Person>> {
        self.note(format!("people {filter}"));
        let person = |account: &str, state: &str| api::Person {
            account: account.into(),
            state: state.into(),
            me: account == "dana",
            ..Default::default()
        };
        let mut out: Vec<api::Person> = self
            .accounts
            .iter()
            .filter(|(account, _)| account.contains(&filter))
            .map(|(account, state)| person(account, state))
            .collect();
        let name = !filter.is_empty()
            && filter
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if name && !out.iter().any(|person| person.account == filter) {
            out.push(person(&filter, api::person::NO_ACCOUNT));
        }
        Ok(out)
    }
    async fn knocks(&self) -> Result<Vec<String>> {
        Ok(self.knocks.borrow().clone())
    }
    async fn calls(&self) -> Result<Vec<api::CallInfo>> {
        Ok(self.calls.borrow().clone())
    }
}

fn text(n: u8, from: &str, at: u64, said: &str) -> api::MessageLine {
    api::MessageLine {
        id: id(n),
        from: from.into(),
        mine: from == "dana",
        sent_ms: at,
        kind: api::kind::TEXT.into(),
        text: said.into(),
        state: api::state::SENT.into(),
        ..Default::default()
    }
}

fn member(account: &str) -> api::Member {
    api::Member {
        account: account.into(),
        ..Default::default()
    }
}

fn fake() -> Fake {
    let line = |n: u8, peer: Option<&str>, title: &str, last: &str, at: u64| api::ConvLine {
        conv: id(n),
        group: peer.is_none(),
        peer: peer.map(str::to_string),
        title: title.into(),
        last_text: last.into(),
        last_at_ms: at,
        ..Default::default()
    };
    let lines = vec![
        api::ConvLine {
            unread: 2,
            last_from: Some("alice".into()),
            ..line(
                ALICE,
                Some("alice"),
                "alice",
                "Are we still on for tonight?",
                NOW - MIN,
            )
        },
        api::ConvLine {
            last_from: Some("bob".into()),
            ..line(
                CLIMBING,
                None,
                "Climbing",
                "rope is packed",
                NOW - 24 * 60 * MIN,
            )
        },
        api::ConvLine {
            request: true,
            unread: 1,
            last_from: Some("mallory".into()),
            ..line(
                MALLORY,
                Some("mallory"),
                "mallory",
                "hello, I have an offer for you",
                NOW - 3 * 24 * 60 * MIN,
            )
        },
        api::ConvLine {
            last_from: Some("dana".into()),
            ..line(
                NOTES,
                Some("dana"),
                api::NOTES_TITLE,
                "buy milk",
                NOW - 40 * 24 * 60 * MIN,
            )
        },
        api::ConvLine {
            waiting: true,
            last_from: Some("dana".into()),
            ..line(BOB, Some("bob"), "bob", "ping", NOW - 41 * 24 * 60 * MIN)
        },
    ];
    let info = |n: u8, group: bool, title: &str, members: &[&str]| {
        (
            id(n),
            api::ConvInfo {
                conv: id(n),
                group,
                title: title.into(),
                members: members.iter().map(|account| member(account)).collect(),
                ..Default::default()
            },
        )
    };
    let mut infos = BTreeMap::from([
        info(ALICE, false, "alice", &["dana", "alice"]),
        info(CLIMBING, true, "Climbing", &["dana", "alice", "bob"]),
        info(NOTES, false, api::NOTES_TITLE, &["dana"]),
        info(MALLORY, false, "mallory", &["dana", "mallory"]),
        info(BOB, false, "bob", &["dana", "bob"]),
    ]);
    infos.get_mut(&id(MALLORY)).unwrap().request = true;
    let call = |n: u8, from: &str, at: u64, note: &str, said: &str| api::MessageLine {
        kind: api::kind::CALL.into(),
        note: note.into(),
        ..text(n, from, at, said)
    };
    let alice = vec![
        text(
            10,
            "alice",
            NOW - 26 * 60 * MIN,
            "Did you see the forecast?",
        ),
        call(
            11,
            "alice",
            NOW - 50 * MIN,
            api::call_note::ANSWERED,
            "video 28",
        ),
        call(
            12,
            "alice",
            NOW - 40 * MIN,
            api::call_note::MISSED,
            "voice 0",
        ),
        api::MessageLine {
            state: api::state::READ.into(),
            reactions: vec![api::Reaction {
                emoji: "+1".into(),
                by: vec!["alice".into()],
            }],
            ..text(13, "dana", NOW - 30 * MIN, "Yes, eight at the usual place")
        },
        api::MessageLine {
            attachments: vec![
                api::AttachmentLine {
                    index: 0,
                    name: "map.png".into(),
                    mime: "image/png".into(),
                    size: 20_000,
                },
                api::AttachmentLine {
                    index: 1,
                    name: "route.gpx".into(),
                    mime: "application/gpx+xml".into(),
                    size: 14_300,
                },
            ],
            ..text(14, "alice", NOW - 5 * MIN, "Here is the way")
        },
        api::MessageLine {
            reply_to: Some(id(13)),
            reply_preview: Some("Yes, eight at the usual".into()),
            ..text(15, "alice", NOW - MIN, "Are we still on for tonight?")
        },
    ];
    let mallory = vec![api::MessageLine {
        attachments: vec![api::AttachmentLine {
            index: 0,
            name: "offer.png".into(),
            mime: "image/png".into(),
            size: 9000,
        }],
        ..text(
            40,
            "mallory",
            NOW - 3 * 24 * 60 * MIN,
            "hello, I have an offer for you",
        )
    }];
    let bob = vec![api::MessageLine {
        state: api::state::WAITING.into(),
        note: "Waiting for @bob to sign in.".into(),
        ..text(50, "dana", NOW - 41 * 24 * 60 * MIN, "ping")
    }];
    let group = vec![
        api::MessageLine {
            kind: api::kind::GROUP.into(),
            note: api::group_note::ADDED.into(),
            ..text(20, "alice", NOW - 25 * 60 * MIN, "bob dana")
        },
        text(21, "bob", NOW - 24 * 60 * MIN, "rope is packed"),
    ];
    Fake {
        status: RefCell::new(api::Status {
            user: "dana".into(),
            keys: api::keys::READY.into(),
            key_version: 1,
            ..Default::default()
        }),
        lines: RefCell::new(lines),
        infos: RefCell::new(infos),
        messages: RefCell::new(BTreeMap::from([
            (id(ALICE), alice),
            (id(MALLORY), mallory),
            (id(BOB), bob),
            (id(CLIMBING), group),
        ])),
        accounts: vec![
            ("dana", api::person::READY),
            ("alice", api::person::READY),
            ("bob", api::person::NO_KEY),
        ],
        ..Default::default()
    }
}

/// A future of the fake's: it never waits.
fn now<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("the fake never waits"),
    }
}

/// What the module does with an input: acts, starts the jobs, takes their answers. The jobs that were started.
fn give(shown: &mut Screenful, plugin: &Fake, input: Input) -> Out {
    let mut out = now(act(shown, plugin, input));
    let mut at = 0;
    while at < out.jobs.len() {
        if let Some(answer) = now(run(plugin, out.jobs[at].clone())) {
            let more = now(act(shown, plugin, answer));
            out.jobs.extend(more.jobs);
        }
        at += 1;
    }
    out
}

fn key(code: &str) -> Input {
    Input::Key(Key {
        code: code.into(),
        ..Default::default()
    })
}

fn press(shown: &mut Screenful, plugin: &Fake, codes: &[&str]) -> Out {
    let mut last = Out::default();
    for code in codes {
        last = give(shown, plugin, key(code));
    }
    last
}

fn write(shown: &mut Screenful, plugin: &Fake, said: &str) {
    for c in said.chars() {
        give(shown, plugin, key(&c.to_string()));
    }
}

fn started(plugin: &Fake, cols: u16, rows: u16) -> Screenful {
    let mut shown = Screenful {
        cols,
        rows,
        now_ms: NOW,
        ..Default::default()
    };
    give(&mut shown, plugin, Input::Start);
    shown
}

/// The screen: the view's lines in a buffer of that size, each row's text.
fn screen(shown: &Screenful) -> Vec<String> {
    let lines = draw::draw(shown, shown.cols, shown.rows);
    assert_eq!(
        lines.len(),
        shown.rows as usize,
        "the whole region is drawn"
    );
    for line in &lines {
        assert!(
            line.width() <= shown.cols as usize,
            "wider than the terminal: {:?}",
            line.to_string()
        );
        assert!(
            line.spans
                .iter()
                .all(|span| span.style.fg.is_none() && span.style.bg.is_none()),
            "a colour was chosen: the terminal's own are used"
        );
    }
    let mut buffer = Buffer::empty(Rect::new(0, 0, shown.cols, shown.rows));
    Paragraph::new(lines).render(buffer.area, &mut buffer);
    (0..shown.rows)
        .map(|y| {
            (0..shown.cols)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn row<'a>(rows: &'a [String], with: &str) -> &'a str {
    rows.iter()
        .find(|row| row.contains(with))
        .unwrap_or_else(|| panic!("no row says {with:?}:\n{}", rows.join("\n")))
}

fn says(rows: &[String], what: &str) -> bool {
    // (A sentence may be broken over rows.)
    rows.join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .contains(what)
}

const SIZES: [(u16, u16); 2] = [(80, 24), (40, 20)];

#[test]
fn the_list_requests_first_then_who_what_when_and_how_many_unread() {
    for (cols, rows) in SIZES {
        let plugin = fake();
        let shown = started(&plugin, cols, rows);
        assert_eq!(plugin.asked("open"), 1);
        let said = screen(&shown);
        assert!(
            said[0].starts_with("Chat  @dana") && said[0].contains("2 unread"),
            "{said:?}"
        );
        assert_eq!(said[2], "Requests 1");
        assert!(says(
            &said,
            "From people who are not in your contacts. They are not told whether you read this."
        ));
        // The request is above the conversations and selected first; an account is always written with its @.
        let request = row(&said, "@mallory");
        assert!(
            request.starts_with("> @mallory") && request.ends_with("9 Dec request"),
            "{request}"
        );
        let alice = row(&said, "@alice");
        assert!(
            alice.contains("Are we") && alice.ends_with("14:04 (2)"),
            "{alice}"
        );
        let group = row(&said, "Climbing");
        assert!(
            group.starts_with("  Climbing")
                && group.contains("@bob: rope")
                && group.ends_with("Yesterday"),
            "{group}"
        );
        assert!(
            row(&said, "You: buy milk").starts_with("  Notes to")
                && row(&said, "You: buy milk").ends_with("2 Nov")
        );
        assert!(row(&said, "@bob ").contains("[waiting] You: pi"));
        // (An account name of ten characters is whole at 40 columns too.)
        assert!(
            cols > 40
                || draw::draw(
                    &Screenful {
                        lines: vec![api::ConvLine {
                            peer: Some("termblwisv".into()),
                            title: "termblwisv".into(),
                            ..Default::default()
                        }],
                        status: shown.status.clone(),
                        opened: true,
                        ..Default::default()
                    },
                    40,
                    20
                )[2]
                .to_string()
                .starts_with("> @termblwisv ")
        );
        let order: Vec<usize> = ["Requests 1", "@mallory", "Chats", "@alice", "Climbing"]
            .iter()
            .map(|what| said.iter().position(|row| row.contains(what)).unwrap())
            .collect();
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{said:?}");

        // What is selected is reversed, what is unread is bold: no colour.
        let lines = draw::draw(&shown, cols, rows);
        let style = |with: &str| {
            lines
                .iter()
                .find(|line| line.to_string().contains(with))
                .unwrap()
                .spans[0]
                .style
                .add_modifier
        };
        assert!(
            style("@mallory").contains(Modifier::REVERSED)
                && style("@alice").contains(Modifier::BOLD)
        );
        assert!(!style("Climbing").intersects(Modifier::BOLD | Modifier::REVERSED));
        assert_eq!(
            hint(&shown),
            "Enter read   a accept   d delete   n new message   r read again   ? help   q leave"
        );
    }
}

#[test]
fn the_keys_of_the_list() {
    let plugin = fake();
    let mut shown = started(&plugin, 80, 24);
    press(&mut shown, &plugin, &["j", "Down"]);
    assert_eq!(shown.lines[shown.selected].title, "Climbing");
    press(&mut shown, &plugin, &["k", "Up", "Up"]);
    assert_eq!(shown.selected, 0);
    press(
        &mut shown,
        &plugin,
        &["Down", "Down", "Down", "Down", "Down", "Down"],
    );
    assert_eq!(shown.selected, 4, "it stops at the last");
    assert_eq!(
        hint(&shown),
        "Enter open   n new message   r read again   ? help   q leave"
    );

    // r reads again: what the plugin has now, the same line still selected.
    plugin.lines.borrow_mut().insert(
        0,
        api::ConvLine {
            conv: id(9),
            peer: Some("carol".into()),
            title: "carol".into(),
            last_text: "new here".into(),
            last_at_ms: NOW,
            unread: 1,
            ..Default::default()
        },
    );
    let asked = plugin.asked("conversations");
    press(&mut shown, &plugin, &["r"]);
    assert_eq!(plugin.asked("conversations"), asked + 1);
    assert!(row(&screen(&shown), "@carol").ends_with("14:05 (1)"));
    assert_eq!(shown.lines[shown.selected].title, "bob");

    // ? says what a terminal does not do; any key goes back. q and Esc leave.
    press(&mut shown, &plugin, &["?"]);
    let help = screen(&shown);
    assert!(
        says(&help, "A terminal has no camera and no microphone")
            && says(&help, "[picture]")
            && says(&help, "Rooms."),
        "{help:?}"
    );
    assert!(
        !press(&mut shown, &plugin, &["q"]).quit && !shown.help,
        "the key that closes the help does nothing else"
    );
    assert!(press(&mut shown, &plugin, &["q"]).quit);
    assert!(press(&mut shown, &plugin, &["Esc"]).quit);
}

#[test]
fn a_conversation_who_said_what_when_how_far_it_got_and_writing_in_it() {
    for (cols, rows) in SIZES {
        let plugin = fake();
        let mut shown = started(&plugin, cols, rows);
        let out = press(&mut shown, &plugin, &["Down", "Enter"]);
        assert_eq!(
            out.jobs,
            vec![Job::MarkRead(id(ALICE))],
            "opening it marks it read"
        );
        assert_eq!(plugin.asked("mark_read 01"), 1);
        let said = screen(&shown);
        assert_eq!(said[0], "@alice");
        // The marks in the page's words, a call's line as the page says it, a picture as a word, reactions as text.
        assert!(
            says(&said, "Video call, 28 s 13:15") && says(&said, "Missed call 13:25"),
            "{said:?}"
        );
        assert!(
            said.contains(&"You  13:35 · Read".to_string())
                && said.contains(&"Yes, eight at the usual place".to_string())
        );
        assert!(said.contains(&"+1 @alice".to_string()));
        assert!(
            said.contains(&"@alice  14:00".to_string())
                && said.contains(&"[picture]".to_string())
                && said.contains(&"[file: route.gpx, 14 KB]".to_string())
        );
        assert!(
            said.contains(&"│ Yes, eight at the usual".to_string())
                && said.contains(&"── Today ──".to_string())
        );
        assert_eq!(said[rows as usize - 2], "> _");
        assert_eq!(
            hint(&shown),
            "Enter send   PgUp/PgDn scroll   Ctrl+R read again   Esc back"
        );
        assert!(
            said.contains(&"── Yesterday ──".to_string())
                && said.contains(&"Did you see the forecast?".to_string())
        );
        // (All of it is on the screen: there is nowhere to scroll to.)
        press(&mut shown, &plugin, &["PageUp", "Up"]);
        assert_eq!(screen(&shown), said);

        // Writing: every key is in the input; Enter sends it through the plugin, and the thread says what the plugin then has.
        write(&mut shown, &plugin, "on my way q");
        press(&mut shown, &plugin, &["Backspace", "Backspace"]);
        assert_eq!(screen(&shown)[rows as usize - 2], "> on my way_");
        let out = press(&mut shown, &plugin, &["Enter"]);
        assert_eq!(
            out.jobs[0],
            Job::Send {
                conv: id(ALICE),
                text: "on my way".into()
            }
        );
        assert_eq!(plugin.asked("send_text on my way"), 1);
        let said = screen(&shown);
        assert!(
            said.contains(&"You  14:05 · Sent".to_string())
                && said.contains(&"on my way".to_string())
                && said[rows as usize - 2] == "> _",
            "{said:?}"
        );
        assert_eq!(plugin.asked("mark_read 01"), 2, "a new last line is read");
        // Nothing but spaces is not sent.
        assert!(press(&mut shown, &plugin, &["Space", "Enter"])
            .jobs
            .is_empty());

        // Esc: what is typed is the plugin's draft, and the list is read again.
        write(&mut shown, &plugin, "later");
        press(&mut shown, &plugin, &["Esc"]);
        assert_eq!(plugin.asked("set_draft  later"), 1);
        assert!(shown.mode == Mode::List && !press(&mut shown, &plugin, &["Enter"]).quit);
        assert_eq!(
            screen(&shown)[rows as usize - 2],
            ">  later_",
            "the draft is in the input again"
        );
    }
}

#[test]
fn a_group_notes_to_self_and_a_message_that_waits() {
    let plugin = fake();
    let mut shown = started(&plugin, 80, 24);
    press(&mut shown, &plugin, &["Down", "Down", "Enter"]);
    let said = screen(&shown);
    assert!(
        said[0].starts_with("Climbing") && said[0].contains("3 members"),
        "{said:?}"
    );
    assert!(
        said.contains(&"@alice added @bob and @dana  13:05".to_string())
            && said.contains(&"@bob  14:05".to_string())
    );
    plugin
        .infos
        .borrow_mut()
        .get_mut(&id(CLIMBING))
        .unwrap()
        .left = true;
    give(&mut shown, &plugin, Input::Changed(id(CLIMBING)));
    write(&mut shown, &plugin, "x");
    let said = screen(&shown);
    assert!(
        says(
            &said,
            "You are no longer in this group. What was said while you were is kept here."
        ) && !said.iter().any(|row| row.starts_with("> "))
    );
    assert_eq!(hint(&shown), "PgUp/PgDn scroll   Esc back");

    press(&mut shown, &plugin, &["Esc", "Down", "Enter"]);
    let said = screen(&shown);
    assert!(
        said[0] == api::NOTES_TITLE && says(&said, "Notes to self: only you read these."),
        "{said:?}"
    );

    press(&mut shown, &plugin, &["Esc", "Down", "Enter"]);
    let said = screen(&shown);
    assert!(
        said[0] == "@bob"
            && said.contains(&"You  14:05 · Waiting for @bob to sign in.".to_string()),
        "{said:?}"
    );
    assert!(said.contains(&"── 1 November 2026 ──".to_string()));
    // Where the plugin says every other member is reached directly, the head says so in the page's word.
    plugin.infos.borrow_mut().get_mut(&id(BOB)).unwrap().direct = true;
    give(&mut shown, &plugin, Input::Changed(id(BOB)));
    assert_eq!(screen(&shown)[0], "@bob  Direct");
    // A narrow terminal: what does not fit beside the name goes under it.
    shown.cols = 30;
    assert!(
        screen(&shown).contains(&"You  14:05".to_string())
            && says(&screen(&shown), "Waiting for @bob to sign in.")
    );
}

#[test]
fn a_new_message_the_plugin_says_who_a_name_is() {
    for (cols, rows) in SIZES {
        let plugin = fake();
        let mut shown = started(&plugin, cols, rows);
        press(&mut shown, &plugin, &["n"]);
        let said = screen(&shown);
        assert!(
            said[0].starts_with("New message") && said[2] == "To: _",
            "{said:?}"
        );
        assert!(
            said.contains(&format!("> @dana  {}", api::NOTES_TITLE))
                && said.contains(&"  @alice".to_string())
        );

        // What cannot be an account's name: said, and Enter opens nothing.
        write(&mut shown, &plugin, "Bad Name");
        assert_eq!(
            plugin.asked("people Bad Name"),
            1,
            "the plugin judges the name, as it is typed"
        );
        let said = screen(&shown);
        assert!(
            said[2] == "To: Bad Name_"
                && says(
                    &said,
                    "\"Bad Name\" cannot be an account name, and nobody you talk to matches it."
                ),
            "{said:?}"
        );
        assert!(
            press(&mut shown, &plugin, &["Enter"]).jobs.is_empty()
                && matches!(shown.mode, Mode::New { .. })
        );
        assert!(!plugin
            .asked
            .borrow()
            .iter()
            .any(|asked| asked.starts_with("open_dm")));

        // A name no account has.
        for _ in 0.."Bad Name".len() {
            press(&mut shown, &plugin, &["Backspace"]);
        }
        write(&mut shown, &plugin, "@zed");
        assert_eq!(
            plugin.asked("people zed"),
            1,
            "written with its @ or without"
        );
        assert!(says(&screen(&shown), "No such account: nobody on this network has the account name “zed”. Check the spelling; an account name is typed exactly."));
        press(&mut shown, &plugin, &["Enter"]);
        assert!(matches!(shown.mode, Mode::New { .. }));

        // An account that has not signed in yet can be written to: the page's sentence. Enter opens the conversation.
        press(
            &mut shown,
            &plugin,
            &["Backspace", "Backspace", "Backspace"],
        );
        write(&mut shown, &plugin, "bob");
        let said = screen(&shown);
        assert!(
            said.contains(&"> @bob".to_string())
                && says(
                    &said,
                    "Waiting for @bob to sign in: until then nothing can be sealed to them."
                ),
            "{said:?}"
        );
        press(&mut shown, &plugin, &["Enter"]);
        assert_eq!(plugin.asked("open_dm bob"), 1);
        assert!(matches!(&shown.mode, Mode::Thread(thread) if thread.info.conv == id(BOB)));

        // Up and Down choose among those offered; Esc goes back.
        press(&mut shown, &plugin, &["Esc", "n", "Down", "Enter"]);
        assert_eq!(plugin.asked("open_dm alice"), 1);
        press(&mut shown, &plugin, &["Esc", "n", "Esc"]);
        assert_eq!(shown.mode, Mode::List);
    }
}

#[test]
fn what_stands_in_the_way_is_said_in_plain_words() {
    for (cols, rows) in SIZES {
        // The vault is locked (a terminal signed in from a key file): no list, what to do, and r asks again.
        let plugin = fake();
        plugin.status.borrow_mut().keys = api::keys::LOCKED.into();
        let mut shown = started(&plugin, cols, rows);
        let said = screen(&shown);
        assert!(
            says(&said, "Unlock your vault to read your messages")
                && says(&said, "the vault of @dana is locked on this device"),
            "{said:?}"
        );
        assert!(says(&said, "Signed in from a key file it has none of them: sign out, then sign in again through the browser.") && says(&said, "run clpsi key unlock dana.") && says(&said, "Press r to try again."));
        assert!(
            !said.join(" ").contains("locked:") && !said.iter().any(|row| row.contains("@alice"))
        );
        assert_eq!(hint(&shown), "r try again   ? help   q leave");
        assert!(
            press(&mut shown, &plugin, &["Enter", "n", "j"])
                .jobs
                .is_empty()
                && shown.mode == Mode::List
        );
        plugin.status.borrow_mut().keys = api::keys::READY.into();
        press(&mut shown, &plugin, &["r"]);
        assert_eq!(plugin.asked("open"), 2);
        assert!(screen(&shown).iter().any(|row| row.contains("@alice")));

        // It is locked later: the plugin says its status changed, and nothing that was read stays on the screen.
        press(&mut shown, &plugin, &["Down", "Enter"]);
        plugin.status.borrow_mut().keys = api::keys::LOCKED.into();
        give(&mut shown, &plugin, Input::Status);
        let said = screen(&shown);
        assert!(
            says(&said, "Unlock your vault") && !says(&said, "usual place"),
            "{said:?}"
        );

        for (keys, title) in [
            (api::keys::PENDING, "Getting your account ready"),
            (
                api::keys::OTHER_PASSKEY,
                "This device used a different passkey",
            ),
            (api::keys::APART, "Your vault cannot be reached from here"),
            ("", "Chat could not start"),
        ] {
            plugin.status.borrow_mut().keys = keys.into();
            give(&mut shown, &plugin, Input::Status);
            assert!(says(&screen(&shown), title), "{keys}: {:?}", screen(&shown));
        }
        assert!(press(&mut shown, &plugin, &["q"]).quit);

        // Nobody is signed in: s is the client's own sign-in.
        let plugin = fake();
        *plugin.status.borrow_mut() = api::Status::default();
        let mut shown = started(&plugin, cols, rows);
        assert!(
            says(&screen(&shown), "Sign in to use Chat")
                && says(&screen(&shown), "Press s to sign in.")
        );
        assert_eq!(press(&mut shown, &plugin, &["s"]).jobs, vec![Job::SignIn]);

        // `open` itself failed: the sentence, never the kind it travelled with.
        let plugin = fake();
        *plugin.open_fails.borrow_mut() = Some(pcp::Error::of(
            pcp::kind::VAULT_LOCKED,
            "the vault of dana is not open",
        ));
        let shown = started(&plugin, cols, rows);
        let said = screen(&shown);
        assert!(
            says(&said, "Chat could not start")
                && says(&said, "Your vault is locked on this device")
                && !said.join(" ").contains("vault-locked"),
            "{said:?}"
        );
        // (Not "sign in": somebody is, and s does nothing.)
        let mut shown = shown;
        assert_eq!(hint(&shown), "r try again   ? help   q leave");
        assert!(press(&mut shown, &plugin, &["s"]).jobs.is_empty());
        // A terminal client that has no such service of the host (met in the walk): said as that.
        *plugin.open_fails.borrow_mut() = Some(pcp::Error::unknown_method("app_secret"));
        press(&mut shown, &plugin, &["r"]);
        let said = screen(&shown);
        assert!(
            says(&said, "This terminal client and Chat do not fit each other")
                && !said.join(" ").contains("app_secret"),
            "{said:?}"
        );
    }
}

#[test]
fn a_refusal_while_sending_gives_back_what_was_typed() {
    let plugin = fake();
    let mut shown = started(&plugin, 80, 24);
    press(&mut shown, &plugin, &["Down", "Enter"]);
    for (error, sentence) in [
        (
            pcp::Error::of(pcp::kind::VAULT_LOCKED, "x"),
            "Your vault is locked on this device, so nothing can be opened or sealed here.",
        ),
        (
            pcp::Error::of(pcp::kind::UNKNOWN_OUTCOME, "timed out"),
            "No answer came: it may still have happened. Read again to see.",
        ),
        (
            pcp::Error::new("nothing can be sent in a group you left"),
            "nothing can be sent in a group you left",
        ),
    ] {
        *plugin.send_fails.borrow_mut() = Some(error);
        write(&mut shown, &plugin, "hello");
        press(&mut shown, &plugin, &["Enter"]);
        let said = screen(&shown);
        assert!(
            shown.failed
                && says(&said, sentence)
                && !said.join(" ").contains("vault-locked:")
                && !said.join(" ").contains("unknown-outcome"),
            "{said:?}"
        );
        assert!(said.contains(&"> hello_".to_string()), "{said:?}");
        for _ in 0..5 {
            press(&mut shown, &plugin, &["Backspace"]);
        }
        assert!(
            !says(&screen(&shown), sentence),
            "the next key takes the sentence away"
        );
    }
}

#[test]
fn a_request_is_read_without_a_receipt_and_accepted_or_deleted() {
    for (cols, rows) in SIZES {
        let plugin = fake();
        let mut shown = started(&plugin, cols, rows);
        let out = press(&mut shown, &plugin, &["Enter"]);
        assert!(
            out.jobs.is_empty() && plugin.asked("mark_read 04") == 0,
            "a stranger is not told it was read"
        );
        let said = screen(&shown);
        assert!(
            said[0].starts_with("@mallory") && said[0].ends_with("request"),
            "{said:?}"
        );
        assert!(
            said.contains(&"@mallory  14:05".to_string())
                && says(&said, "hello, I have an offer for you")
        );
        assert!(says(&said, "@mallory is not in your contacts. Accept to answer and to see what is attached; they are not told whether you read this."));
        assert!(said.contains(&"a: Accept   d: Delete".to_string()));
        assert!(
            !said
                .iter()
                .any(|row| row.contains("[picture]") || row.starts_with("> ")),
            "of a request the text only, and nothing is written"
        );
        write(&mut shown, &plugin, "hi");
        assert!(matches!(&shown.mode, Mode::Thread(thread) if thread.input.is_empty()));
        assert_eq!(
            hint(&shown),
            "a accept   d delete   PgUp/PgDn scroll   Esc back"
        );

        // Accept: the conversation is one like the others.
        let out = press(&mut shown, &plugin, &["a"]);
        assert_eq!(plugin.asked("accept_request 04"), 1);
        assert_eq!(out.jobs, vec![Job::MarkRead(id(MALLORY))]);
        let said = screen(&shown);
        assert!(
            said[0] == "@mallory"
                && said.contains(&"[picture]".to_string())
                && said[rows as usize - 2] == "> _",
            "{said:?}"
        );
        press(&mut shown, &plugin, &["Esc"]);
        assert!(!screen(&shown).iter().any(|row| row.contains("Requests")));

        // From the list: a accepts and opens, d deletes.
        let plugin = fake();
        let mut shown = started(&plugin, cols, rows);
        press(&mut shown, &plugin, &["a"]);
        assert!(
            plugin.asked("accept_request 04") == 1
                && matches!(&shown.mode, Mode::Thread(thread) if thread.info.conv == id(MALLORY) && !thread.info.request)
        );
        let plugin = fake();
        let mut shown = started(&plugin, cols, rows);
        press(&mut shown, &plugin, &["d"]);
        assert_eq!(plugin.asked("decline_request 04"), 1);
        let said = screen(&shown);
        assert!(
            !said.iter().any(|row| row.contains("@mallory"))
                && said.last().unwrap() == "Request deleted.",
            "{said:?}"
        );
        // (a and d do nothing on a conversation that is no request.)
        press(&mut shown, &plugin, &["a", "d"]);
        assert!(
            plugin.asked("accept_request 01") == 0
                && plugin.asked("decline_request 01") == 0
                && shown.mode == Mode::List
        );
        // Deleting it from inside it.
        let plugin = fake();
        let mut shown = started(&plugin, cols, rows);
        press(&mut shown, &plugin, &["Enter", "d"]);
        assert!(plugin.asked("decline_request 04") == 1 && shown.mode == Mode::List);
    }
}

#[test]
fn a_call_that_comes_in_is_a_line_and_a_knock_too() {
    for (cols, rows) in SIZES {
        let plugin = fake();
        let mut shown = started(&plugin, cols, rows);
        let ringing = api::CallInfo {
            call: id(70),
            conv: id(ALICE),
            from: "alice".into(),
            video: true,
            state: api::call_state::RINGING_IN.into(),
            at_ms: NOW,
            ..Default::default()
        };
        give(&mut shown, &plugin, Input::Call(ringing.clone()));
        assert_eq!(
            screen(&shown)[1],
            "@alice is calling: answer in the browser"
        );
        // It is said wherever the person is, and there is nothing to press for it.
        press(&mut shown, &plugin, &["Down", "Down", "Enter"]);
        assert!(
            screen(&shown)[0].starts_with("Climbing")
                && screen(&shown)[1] == "@alice is calling: answer in the browser"
        );
        // A call this device makes, or one that is on, is not a line: only one that rings here.
        give(
            &mut shown,
            &plugin,
            Input::Call(api::CallInfo {
                state: api::call_state::ACTIVE.into(),
                ..ringing.clone()
            }),
        );
        assert!(!says(&screen(&shown), "is calling"));
        give(&mut shown, &plugin, Input::Call(ringing.clone()));
        give(
            &mut shown,
            &plugin,
            Input::Call(api::CallInfo {
                state: api::call_state::ENDED.into(),
                reason: api::call_reason::MISSED.into(),
                ..ringing.clone()
            }),
        );
        assert!(!says(&screen(&shown), "is calling") && shown.calls.is_empty());

        // A group's call names the group; one that rang before the view started is read with the list.
        *plugin.calls.borrow_mut() = vec![api::CallInfo {
            conv: id(CLIMBING),
            group: true,
            from: "bob".into(),
            ..ringing
        }];
        *plugin.knocks.borrow_mut() = vec!["erin".into()];
        press(&mut shown, &plugin, &["Esc"]);
        let said = screen(&shown);
        assert!(
            says(&said, "@bob is calling in Climbing: answer in the browser")
                && says(&said, "@erin wants to write to you."),
            "{said:?}"
        );
        *plugin.knocks.borrow_mut() = Vec::new();
        give(&mut shown, &plugin, Input::Knock);
        assert!(!says(&screen(&shown), "wants to write"));
    }
}

#[test]
fn what_the_plugin_says_changed_is_read_again_without_a_key() {
    let plugin = fake();
    let mut shown = started(&plugin, 80, 24);
    // In the list: a new last line and its count.
    {
        let mut lines = plugin.lines.borrow_mut();
        (lines[1].last_text, lines[1].unread, lines[1].last_at_ms) =
            ("who brings the tent?".into(), 3, NOW);
    }
    give(&mut shown, &plugin, Input::Changed(id(CLIMBING)));
    let group = row(&screen(&shown), "Climbing").to_string();
    assert!(
        group.contains("who brings the tent?") && group.ends_with("14:05 (3)"),
        "{group}"
    );
    assert_eq!(shown.selected, 0, "what is selected stays selected");

    // In a conversation: the new message is there, it is marked read, and what is being typed stays.
    press(&mut shown, &plugin, &["Down", "Enter"]);
    write(&mut shown, &plugin, "half a sen");
    give(
        &mut shown,
        &plugin,
        Input::Typing {
            conv: id(ALICE),
            account: "alice".into(),
            on: true,
        },
    );
    assert!(screen(&shown).contains(&"@alice is typing…".to_string()));
    give(
        &mut shown,
        &plugin,
        Input::Typing {
            conv: id(CLIMBING),
            account: "bob".into(),
            on: true,
        },
    );
    assert!(!says(&screen(&shown), "@bob"));
    plugin
        .messages
        .borrow_mut()
        .get_mut(&id(ALICE))
        .unwrap()
        .push(text(16, "alice", NOW, "Bring the lamp"));
    let out = give(&mut shown, &plugin, Input::Changed(id(ALICE)));
    assert_eq!(out.jobs, vec![Job::MarkRead(id(ALICE))]);
    let said = screen(&shown);
    assert!(
        said.contains(&"Bring the lamp".to_string())
            && said.contains(&"> half a sen_".to_string())
            && !says(&said, "is typing"),
        "{said:?}"
    );
    // The plugin says the same conversation changed again (its own receipt): nothing new, nothing marked again.
    assert!(give(&mut shown, &plugin, Input::Changed(id(ALICE)))
        .jobs
        .is_empty());
    // Another conversation's change is not this screen's.
    let asked = plugin.asked("messages last");
    give(&mut shown, &plugin, Input::Changed(id(CLIMBING)));
    assert_eq!(plugin.asked("messages last"), asked);

    // Work that waits for a transaction: `sync` is called, as the page calls it.
    assert_eq!(
        give(&mut shown, &plugin, Input::SyncWanted).jobs,
        vec![Job::Sync]
    );
    assert_eq!(plugin.asked("sync"), 1);
    plugin.status.borrow_mut().pending = 2;
    assert_eq!(
        give(&mut shown, &plugin, Input::Status).jobs,
        vec![Job::Sync]
    );
    let plugin = fake();
    plugin.status.borrow_mut().pending = 1;
    let mut shown = Screenful {
        cols: 80,
        rows: 24,
        now_ms: NOW,
        ..Default::default()
    };
    assert_eq!(
        give(&mut shown, &plugin, Input::Start).jobs,
        vec![Job::Sync],
        "what waited while nobody was here"
    );
}

#[test]
fn a_long_thread_is_read_a_page_at_a_time() {
    let plugin = fake();
    let many: Vec<api::MessageLine> = (0..120u8)
        .map(|n| {
            text(
                100 + n,
                if n % 2 == 0 { "alice" } else { "dana" },
                NOW - (120 - n as u64) * MIN,
                &format!("line {n}"),
            )
        })
        .collect();
    plugin.messages.borrow_mut().insert(id(ALICE), many);
    let mut shown = started(&plugin, 80, 24);
    press(&mut shown, &plugin, &["Down", "Enter"]);
    let said = screen(&shown);
    assert!(said.contains(&"line 119".to_string()) && !said.contains(&"line 100".to_string()));
    let read = |shown: &Screenful| match &shown.mode {
        Mode::Thread(thread) => (thread.messages.len(), thread.earlier.is_some()),
        _ => panic!("no conversation is open"),
    };
    assert_eq!(read(&shown), (50, true));
    // PgUp to the top of what is read, then past it: the page above is read, and the place is kept.
    let mut pages = 0;
    while plugin.asked("messages before") == 0 {
        press(&mut shown, &plugin, &["PageUp"]);
        pages += 1;
        assert!(pages < 20);
    }
    assert_eq!(read(&shown), (100, true));
    assert!(
        screen(&shown).iter().any(|row| row
            .strip_prefix("line ")
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (55..=71).contains(&n))),
        "{:?}",
        screen(&shown)
    );
    for _ in 0..40 {
        press(&mut shown, &plugin, &["PageUp"]);
    }
    assert_eq!(read(&shown), (120, false));
    let said = screen(&shown);
    assert!(
        said.contains(&"line 0".to_string())
            && !said.iter().any(|row| row.contains("earlier messages")),
        "{said:?}"
    );
    // The wheel's rows and PgDn come back down; a message that comes in does not move what is being read.
    press(&mut shown, &plugin, &["Down", "Up"]);
    assert_eq!(screen(&shown), said);
    for _ in 0..40 {
        press(&mut shown, &plugin, &["PageDown"]);
    }
    assert!(screen(&shown).contains(&"line 119".to_string()));

    // The list: more than a page of conversations is read as the selection reaches its end.
    let plugin = fake();
    *plugin.lines.borrow_mut() = (0..70u8)
        .map(|n| api::ConvLine {
            conv: id(100 + n),
            peer: Some(format!("user{n}")),
            title: format!("user{n}"),
            last_at_ms: NOW,
            ..Default::default()
        })
        .collect();
    let mut shown = started(&plugin, 40, 20);
    assert!(shown.lines.len() == 50 && shown.more.is_some());
    for _ in 0..80 {
        press(&mut shown, &plugin, &["j"]);
    }
    assert!(shown.lines.len() == 70 && shown.more.is_none() && shown.selected == 69);
    assert!(row(&screen(&shown), "@user69").starts_with("> @user69"));
}

#[test]
fn nothing_another_account_wrote_reaches_the_terminal_as_anything_but_characters() {
    let plugin = fake();
    {
        let mut lines = plugin.lines.borrow_mut();
        lines[0].last_text = "\u{1b}[31mred\u{7}\nsecond line".into();
        plugin
            .messages
            .borrow_mut()
            .get_mut(&id(ALICE))
            .unwrap()
            .push(text(17, "alice", NOW, "one\u{1b}[2Jtwo\r\nthree\tfour"));
    }
    let mut shown = started(&plugin, 80, 24);
    assert!(row(&screen(&shown), "@alice").contains("[31mred second line"));
    press(&mut shown, &plugin, &["Down", "Enter"]);
    let said = screen(&shown);
    assert!(
        said.contains(&"one[2Jtwo".to_string()) && said.contains(&"three four".to_string()),
        "{said:?}"
    );
    assert!(draw::draw(&shown, 80, 24)
        .iter()
        .all(|line| line.to_string().chars().all(|c| !c.is_control())));
}

#[test]
fn the_words_and_the_measures() {
    assert_eq!(draw::wrap("one two three", 7), ["one two", "three"]);
    assert_eq!(draw::wrap("abcdefghij kl", 4), ["abcd", "efgh", "ij", "kl"]);
    assert_eq!(draw::wrap("a\n\nb", 10), ["a", "", "b"]);
    assert_eq!(draw::cut("abcdef", 4), "abc…");
    assert_eq!(draw::cut("abc", 4), "abc");
    assert_eq!(
        (
            draw::clock(NOW),
            draw::day_name(NOW, NOW),
            draw::day_name(NOW - 24 * 60 * MIN, NOW)
        ),
        (
            "14:05".to_string(),
            "Today".to_string(),
            "Yesterday".to_string()
        )
    );
    assert_eq!(
        (
            draw::day_name(NOW - 9 * 24 * 60 * MIN, NOW),
            draw::list_time(NOW - 9 * 24 * 60 * MIN, NOW),
            draw::list_time(0, NOW)
        ),
        (
            "3 December 2026".to_string(),
            "3 Dec".to_string(),
            String::new()
        )
    );
    assert_eq!(
        (draw::lasted(45), draw::lasted(192), draw::lasted(3840)),
        (
            "45 s".to_string(),
            "3 min 12 s".to_string(),
            "1 h 4 min".to_string()
        )
    );
    assert_eq!(
        (
            draw::size_of(812),
            draw::size_of(14_300),
            draw::size_of(1_258_291)
        ),
        (
            "812 B".to_string(),
            "14 KB".to_string(),
            "1.2 MB".to_string()
        )
    );
    let call = |note: &str, said: &str| {
        draw::call_said(&api::MessageLine {
            kind: api::kind::CALL.into(),
            note: note.into(),
            text: said.into(),
            ..Default::default()
        })
    };
    assert_eq!(
        call(api::call_note::ANSWERED, "voice 192"),
        "Call, 3 min 12 s"
    );
    assert_eq!(call(api::call_note::MISSED, "video 0"), "Missed video call");
    assert_eq!(
        call(api::call_note::NO_ANSWER, "voice 0"),
        "No answer to your call"
    );
    assert_eq!(
        call(api::call_note::BUSY, "video 0"),
        "Busy: your video call was not taken"
    );
    assert_eq!(
        (
            call(api::call_note::DECLINED, "voice 0"),
            call(api::call_note::CANCELLED, "voice 0")
        ),
        ("Declined call".to_string(), "Cancelled call".to_string())
    );
    let state = |state: &str, note: &str| {
        draw::state_said(&api::MessageLine {
            state: state.into(),
            note: note.into(),
            ..Default::default()
        })
    };
    assert_eq!(
        (
            state(api::state::SENDING, ""),
            state(api::state::DELIVERED, ""),
            state(api::state::FAILED, "")
        ),
        (
            "Sending".to_string(),
            "Delivered".to_string(),
            "Not sent".to_string()
        )
    );
    assert_eq!(
        state(api::state::FAILED, "the account has no fuel"),
        "Not sent: the account has no fuel"
    );
    assert_eq!(
        state(api::state::WAITING, "too large for the mailbox"),
        "Waiting: too large for the mailbox"
    );
    let group = |note: &str, said: &str, mine: bool| {
        draw::system_said(&api::MessageLine {
            kind: api::kind::GROUP.into(),
            from: "alice".into(),
            mine,
            note: note.into(),
            text: said.into(),
            ..Default::default()
        })
    };
    assert_eq!(
        group(api::group_note::CREATED, "Climbing", true),
        "You created the group “Climbing”"
    );
    assert_eq!(
        group(api::group_note::REMOVED, "bob carol erin", false),
        "@alice removed @bob, @carol and @erin"
    );
    assert_eq!(
        (
            group(api::group_note::LEFT, "", false),
            group(api::group_note::PICTURE, "", false)
        ),
        (
            "@alice left the group".to_string(),
            "@alice removed the group’s picture".to_string()
        )
    );
    assert_eq!(
        draw::system_said(&api::MessageLine {
            kind: api::kind::SAFETY.into(),
            from: "alice".into(),
            ..Default::default()
        }),
        "The safety info of @alice changed"
    );
}

/// To look at the screens: `cargo test ... -- --ignored --nocapture look`.
#[test]
#[ignore]
fn look() {
    for (cols, rows) in SIZES {
        let show = |what: &str, shown: &Screenful| {
            println!(
                "\n{what} {cols}x{rows}\n+{}+\n{}\n+{}+",
                "-".repeat(cols as usize),
                screen(shown)
                    .iter()
                    .map(|row| format!("|{row:<w$}|", w = cols as usize))
                    .collect::<Vec<_>>()
                    .join("\n"),
                "-".repeat(cols as usize)
            )
        };
        let plugin = fake();
        let mut shown = started(&plugin, cols, rows);
        give(
            &mut shown,
            &plugin,
            Input::Call(api::CallInfo {
                call: id(70),
                conv: id(ALICE),
                from: "alice".into(),
                state: api::call_state::RINGING_IN.into(),
                ..Default::default()
            }),
        );
        show("the list", &shown);
        press(&mut shown, &plugin, &["Enter"]);
        show("a request", &shown);
        press(&mut shown, &plugin, &["Esc", "Down", "Enter"]);
        write(&mut shown, &plugin, "on my way");
        show("a conversation", &shown);
        press(&mut shown, &plugin, &["Esc", "n"]);
        write(&mut shown, &plugin, "Bad Name");
        show("a new message", &shown);
        press(&mut shown, &plugin, &["Esc", "?"]);
        show("help", &shown);
        plugin.status.borrow_mut().keys = api::keys::LOCKED.into();
        press(&mut shown, &plugin, &["q"]);
        give(&mut shown, &plugin, Input::Status);
        show("the vault is locked", &shown);
    }
}
