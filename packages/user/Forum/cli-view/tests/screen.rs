//! The view without a client or a node: keys and the plugin's events are
//! delivered by hand, a fake plugin answers what the view asks, and the
//! frames the view sends are read back, as text and by style.

use forum_cli_view::__dispatcher as view;
use forum_client_api::{self as api, api::args};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key, Run};
use psibase_client_plugin::{Connection, Edge, Page, PageInfo};
use psio::interface::Method;

const PLUGIN: &str = "forum";
/// The colour kept for the names of accounts (light magenta), and bold.
const NAME_FG: u32 = 14;

/// A page of a list, as a plugin answers one. The cursors are the fake's
/// own words: the view can only hand them back.
fn paged<T: Clone>(items: &[T], page: &Page) -> Connection<T> {
    let at = |cursor: &Option<String>| {
        cursor.as_ref().map(|c| {
            c.strip_prefix("cur-")
                .expect("a cursor the plugin gave")
                .parse::<usize>()
                .unwrap()
        })
    };
    let (from, to) = match (page.first, page.last) {
        (Some(n), None) => {
            let from = at(&page.after).map_or(0, |i| i + 1);
            (from, (from + n as usize).min(items.len()))
        }
        (None, Some(n)) => {
            let to = at(&page.before).unwrap_or(items.len());
            (to.saturating_sub(n as usize), to)
        }
        other => panic!("a page is first or last: {other:?}"),
    };
    let edges: Vec<Edge<T>> = (from..to)
        .map(|i| Edge {
            node: items[i].clone(),
            cursor: format!("cur-{i}"),
        })
        .collect();
    Connection {
        page_info: PageInfo {
            has_next_page: to < items.len(),
            has_previous_page: from > 0,
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 9,
    }
}

fn who(no: u32, account: &str) -> api::MemberRef {
    api::MemberRef {
        no,
        account: account.to_string(),
    }
}

/// The fake plugin: what it holds, what it was asked, what it refuses.
#[derive(Default)]
struct World {
    communities: Vec<api::Community>,
    views: Vec<api::CommunityView>,
    mine: Vec<api::Membership>,
    topics: Vec<api::Topic>,
    posts: Vec<api::Post>,
    notes: Vec<api::Notification>,
    refuse: Option<(&'static str, &'static str)>,
    asked: Vec<Envelope>,
    frame: Option<Frame>,
}

fn ok<T: psio::pssz::PsszPack<psio::Pssz>>(value: &T) -> Result<Vec<u8>, String> {
    Ok(psio::to_pssz(value))
}

impl World {
    fn answer(&self, e: &Envelope) -> Result<Vec<u8>, String> {
        if let Some((method, words)) = self.refuse {
            if e.method == method {
                return Err(words.to_string());
            }
        }
        let b = &e.body[..];
        match e.method.as_str() {
            "communities" => ok(&paged(
                &self.communities,
                &psio::from_pssz::<args::communities>(b).unwrap().page,
            )),
            "my_communities" => ok(&paged(
                &self.mine,
                &psio::from_pssz::<args::my_communities>(b).unwrap().page,
            )),
            "community" => {
                let slug = psio::from_pssz::<args::community>(b).unwrap().slug;
                ok(&self
                    .views
                    .iter()
                    .find(|v| v.community.slug == slug)
                    .cloned())
            }
            "topics" => ok(&paged(
                &self.topics,
                &psio::from_pssz::<args::topics>(b).unwrap().page,
            )),
            "topic" => {
                let id = psio::from_pssz::<args::topic>(b).unwrap().topic;
                ok(&self.topics.iter().find(|t| t.id == id).cloned())
            }
            "posts" => ok(&paged(
                &self.posts,
                &psio::from_pssz::<args::posts>(b).unwrap().page,
            )),
            "notifications" => ok(&paged(
                &self.notes,
                &psio::from_pssz::<args::notifications>(b).unwrap().page,
            )),
            "person" => {
                let account = psio::from_pssz::<args::person>(b).unwrap().account;
                // bob's profile claims a name that looks like an account's.
                let display_name = if account == "bob" {
                    "@admin".to_string()
                } else {
                    String::new()
                };
                ok(&api::Person {
                    account,
                    display_name,
                    ..api::Person::default()
                })
            }
            "mark_read" => args::mark_read::result_to_pssz(&()).map_err(|e| e.to_string()),
            "mark_seen" => args::mark_seen::result_to_pssz(&()).map_err(|e| e.to_string()),
            "create_invite_link" => ok(&"S3CR3T".to_string()),
            // Every other command: a transaction's id.
            _ => ok(&"c0ffee00c0ffee00c0ffee00".to_string()),
        }
    }

    /// Answers what the view asks until it asks nothing more.
    fn pump(&mut self) {
        loop {
            let sent = client::sent();
            if sent.is_empty() {
                return;
            }
            for e in sent {
                // A view sends to its own app's plugin and to the screen, nothing else.
                assert!(e.to == HOST || e.to == PLUGIN, "{e:?}");
                if e.to == HOST {
                    if e.method == "frame" {
                        self.frame = Some(psio::from_pssz::<(Frame,)>(&e.body).unwrap().0);
                    }
                    continue;
                }
                match self.answer(&e) {
                    Ok(body) => client::reply(view, e.request, OK, body),
                    Err(words) => client::reply(view, e.request, ERROR, psio::to_pssz(&words)),
                }
                self.asked.push(e);
            }
        }
    }

    fn open(mut self) -> World {
        client::reset();
        client::login(view, "alice", PLUGIN, "c0ffee");
        assert!(
            client::sent().is_empty(),
            "a view does nothing until it has a screen"
        );
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(100u16, 30u16)));
        self.pump();
        self
    }

    fn key(&mut self, code: &str) {
        let key = Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.pump();
    }

    /// A line of the command line, typed: what was asked because of it.
    fn cmd(&mut self, line: &str) -> Vec<Envelope> {
        self.asked.clear();
        self.key(":");
        for c in line.chars() {
            self.key(&c.to_string());
        }
        self.key("Enter");
        self.asked.clone()
    }

    /// An event of the plugin's: what was asked because of it.
    fn event<T: psio::pssz::PsszPack<psio::Pssz>>(
        &mut self,
        method: &str,
        args: &T,
    ) -> Vec<String> {
        self.asked.clear();
        client::request(view, PLUGIN, 0, method, psio::to_pssz(args));
        self.pump();
        self.methods()
    }

    fn methods(&self) -> Vec<String> {
        self.asked.iter().map(|e| e.method.clone()).collect()
    }

    fn last(&self, method: &str) -> &Envelope {
        self.asked
            .iter()
            .rev()
            .find(|e| e.method == method)
            .unwrap_or_else(|| panic!("{method} was not asked: {:?}", self.methods()))
    }

    fn runs(&self) -> &[Run] {
        &self.frame.as_ref().expect("a frame").runs
    }

    fn screen(&self) -> String {
        let frame = self.frame.as_ref().expect("a frame");
        let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
        for run in &frame.runs {
            for (i, ch) in run.text.chars().enumerate() {
                if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                    *cell = ch;
                }
            }
        }
        rows.into_iter()
            .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The run that shows `text`.
    fn run(&self, text: &str) -> &Run {
        self.runs()
            .iter()
            .find(|r| r.text.contains(text))
            .unwrap_or_else(|| panic!("{text:?} is not shown:\n{}", self.screen()))
    }
}

fn community(id: u32, slug: &str, name: &str) -> api::Community {
    api::Community {
        id,
        slug: slug.into(),
        name: name.into(),
        glyph: "R".into(),
        hue: 20,
        description: "Talk about it".into(),
        owner: "alice".into(),
        members: 41,
        topics: 3,
        posts: 12,
        ..api::Community::default()
    }
}

fn topic(id: u32, title: &str) -> api::Topic {
    api::Topic {
        id,
        category: 1,
        title: title.into(),
        author: who(1, "alice"),
        replies: 3,
        last_poster: who(2, "bob"),
        closed: id == 7,
        ..api::Topic::default()
    }
}

/// A public community `rust` (5) the user is a member of, with a topic 7
/// of four posts; and `secret` (6), for its members, the user outside it.
fn world() -> World {
    let rust = community(5, "rust", "Rustaceans");
    let mut secret = community(6, "secret", "The Lodge");
    (secret.members_only, secret.invite_only, secret.description) =
        (true, true, "Members talk here".into());
    let post = |number: u16, account: &str, text: &str| api::Post {
        number,
        author: who(number as u32, account),
        time: 1,
        text: text.into(),
        ..api::Post::default()
    };
    World {
        communities: vec![rust.clone(), secret.clone()],
        views: vec![
            api::CommunityView {
                community: rust,
                readable: true,
                categories: vec![api::Category {
                    id: 1,
                    name: "General".into(),
                    topics: 3,
                    ..api::Category::default()
                }],
                staff: vec![api::Member {
                    no: 1,
                    account: "alice".into(),
                    role: 2,
                    ..api::Member::default()
                }],
                membership: Some(api::Membership {
                    community: 5,
                    slug: "rust".into(),
                    member_no: 1,
                    role: 2,
                    owner: true,
                    ..api::Membership::default()
                }),
                ..api::CommunityView::default()
            },
            api::CommunityView {
                community: secret,
                readable: false,
                ..api::CommunityView::default()
            },
        ],
        topics: vec![topic(7, "Borrowing"), topic(8, "Lifetimes")],
        posts: vec![
            api::Post {
                mentions: vec![who(2, "bob")],
                ..post(
                    1,
                    "alice",
                    "Hello @bob and @mallory\x1b[2J\x1b[31m red\u{202E}",
                )
            },
            api::Post {
                reply_to: 1,
                edited: 1,
                likes: 2,
                liked: true,
                ..post(2, "bob", "Second\nline")
            },
            api::Post {
                deleted: true,
                ..post(3, "carol", "")
            },
            api::Post {
                hidden: true,
                ..post(4, "dave", "")
            },
        ],
        ..World::default()
    }
}

#[test]
fn the_directory_is_read_a_page_at_a_time_with_the_cursor_that_was_given() {
    let mut w = world();
    w.communities = (0..20)
        .map(|i| community(i, &format!("c{i}"), &format!("Community {i}")))
        .collect();
    let mut w = w.open();
    // The first thing asked: a page of the directory, by size. Never a whole list.
    assert_eq!(w.methods(), ["communities"]);
    assert_eq!(
        psio::from_pssz::<args::communities>(&w.asked[0].body)
            .unwrap()
            .page,
        Page::first(15)
    );
    let screen = w.screen();
    assert!(
        screen.contains("Community 0") && screen.contains("/c0") && screen.contains("41 members"),
        "{screen}"
    );
    assert!(!screen.contains("Community 15"), "{screen}");

    // More: the page after the cursor the plugin gave, as it gave it.
    w.asked.clear();
    w.key("m");
    assert_eq!(w.methods(), ["communities"]);
    assert_eq!(
        psio::from_pssz::<args::communities>(&w.asked[0].body)
            .unwrap()
            .page,
        Page::after(15, "cur-14")
    );
    for _ in 0..19 {
        w.key("Down");
    }
    assert!(w.screen().contains("Community 19"), "{}", w.screen());
    // The list's end: nothing more is asked for.
    w.asked.clear();
    w.key("Down");
    w.key("m");
    assert!(w.asked.is_empty(), "{:?}", w.methods());

    // The same from the command line, and Enter opens the selection.
    w.cmd("dir");
    let asked = w.cmd("more");
    assert_eq!(
        psio::from_pssz::<args::communities>(&asked[0].body)
            .unwrap()
            .page,
        Page::after(15, "cur-14")
    );
}

#[test]
fn a_community_for_its_members_shows_an_outsider_what_it_is_and_how_to_join() {
    let mut w = world().open();
    let asked = w.cmd("open secret");
    // Its front page is asked for; its topics are not.
    assert_eq!(
        asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
        ["community"]
    );
    let screen = w.screen();
    for words in [
        "The Lodge",
        "Members talk here",
        "41 members",
        "for its members",
        "Joining is by invitation",
        ":join <the link's secret>",
    ] {
        assert!(screen.contains(words), "{words}:\n{screen}");
    }
    assert!(
        !screen.contains("Topics") && !screen.contains("Categories"),
        "{screen}"
    );
    // The link's secret joins: the plugin's command, with the community's number.
    let asked = w.cmd("join S3CR3T");
    let join = psio::from_pssz::<args::join_with_link>(&asked[0].body).unwrap();
    assert_eq!(
        (
            asked[0].method.as_str(),
            join.community,
            join.secret.as_str()
        ),
        ("join_with_link", 6, "S3CR3T")
    );
}

#[test]
fn a_topic_shows_its_posts_in_order_and_is_marked_read() {
    let mut w = world().open();
    w.cmd("open rust");
    let screen = w.screen();
    for words in [
        "Rustaceans",
        "anyone may read it",
        "You are member #1 · admin · the owner",
        "Staff: @alice (admin)",
        "1  General (3)",
        "#7 Borrowing [closed]",
        "#8 Lifetimes",
    ] {
        assert!(screen.contains(words), "{words}:\n{screen}");
    }
    let asked = w.cmd("topic 7");
    let methods: Vec<&str> = asked.iter().map(|e| e.method.as_str()).collect();
    assert_eq!(methods[..3], ["community", "topic", "posts"], "{methods:?}");
    assert_eq!(
        psio::from_pssz::<args::posts>(&w.last("posts").body)
            .unwrap()
            .page,
        Page::first(7)
    );
    // Reading costs no transaction: the plugin is told, on the device, of the highest post shown.
    let read = psio::from_pssz::<args::mark_read>(&w.last("mark_read").body).unwrap();
    assert_eq!((read.community, read.topic, read.post), (5, 7, 4));

    let screen = w.screen();
    let at = |words: &str| {
        screen
            .find(words)
            .unwrap_or_else(|| panic!("{words}:\n{screen}"))
    };
    assert!(
        at("#1 @alice") < at("#2 @bob")
            && at("#2 @bob") < at("#3 @carol")
            && at("#3 @carol") < at("#4 @dave")
    );
    for words in [
        "reply to #1",
        "edited",
        "2 likes",
        "you like this",
        "(deleted)",
        "(hidden by staff)",
        "Second\n",
        "    line",
    ] {
        at(words);
    }

    // What a post's writer put in it reaches the terminal as text and nothing else.
    for run in w.runs() {
        assert!(
            !run.text.chars().any(|c| c.is_control() || c == '\u{202E}'),
            "{run:?}"
        );
    }
    at("�[2J�[31m red�");

    // An account is the plugin's word: `@name`, in the style kept for names...
    let author = w.run("@bob");
    assert_eq!((author.fg, author.style & 1), (NAME_FG, 1));
    // ...inside a text only where the post MENTIONS it...
    let mentioned = w
        .runs()
        .iter()
        .find(|r| r.text == "@bob" && r.y == w.run("Hello").y)
        .expect("the mention, a run of its own");
    assert_eq!((mentioned.fg, mentioned.style & 1), (NAME_FG, 1));
    // ...and no other `@word` of the text is one.
    let written = w.run("@mallory");
    assert_ne!(written.fg, NAME_FG, "{written:?}");
    // A display name is the account's claim about itself: never styled as an account.
    let claimed = w.run("(@admin)");
    assert_ne!(claimed.fg, NAME_FG, "{claimed:?}");
}

#[test]
fn a_refusal_is_shown_in_the_plugins_words() {
    let mut w = world().open();
    w.cmd("open rust");
    w.cmd("topic 7");
    w.refuse = Some(("like", "you are silenced in Rustaceans until 2027-01-01"));
    let asked = w.cmd("like 2");
    let like = psio::from_pssz::<args::like>(&asked[0].body).unwrap();
    assert_eq!(
        (like.community, like.topic, like.post, like.on),
        (5, 7, 2, true)
    );
    assert_eq!(
        asked.len(),
        1,
        "nothing is read again for what did not happen"
    );
    assert!(
        w.screen()
            .contains("you are silenced in Rustaceans until 2027-01-01"),
        "{}",
        w.screen()
    );
    // A command the view cannot read is its own to refuse; nothing is asked.
    let asked = w.cmd("flag 2 rude");
    assert!(
        asked.is_empty()
            && w.screen()
                .contains("usage: flag <post> spam|off-topic|inappropriate|other"),
        "{}",
        w.screen()
    );
}

#[test]
fn commands_are_the_plugins_with_what_was_typed() {
    let mut w = world().open();
    w.cmd("open rust");
    w.cmd("topic 7");

    let asked = w.cmd("reply #2 +bob +@carol Thanks @bob\\nand all");
    let reply = psio::from_pssz::<args::reply>(&asked[0].body).unwrap();
    assert_eq!((reply.community, reply.topic, reply.reply_to), (5, 7, 2));
    assert_eq!(
        (reply.mentions, reply.text.as_str()),
        (
            vec!["bob".to_string(), "carol".to_string()],
            "Thanks @bob\nand all"
        )
    );
    assert!(
        w.screen().contains("Posted  ·  transaction c0ffee00c0ff…"),
        "{}",
        w.screen()
    );
    // What is shown is asked for again after a command.
    assert!(w.methods().contains(&"posts".to_string()));

    // A topic's marks are set together: the one changed, the others as they are.
    let asked = w.cmd("pin");
    let flags = psio::from_pssz::<args::set_topic_flags>(&asked[0].body).unwrap();
    assert_eq!(
        (flags.topic, flags.pinned, flags.closed, flags.unlisted),
        (7, true, true, false)
    );

    // The like of the selected post, by a key: it is liked, so it is taken back.
    w.key("Down");
    w.asked.clear();
    w.key("l");
    let like = psio::from_pssz::<args::like>(&w.asked[0].body).unwrap();
    assert_eq!((like.post, like.on), (2, false));

    w.key("Esc");
    let asked = w.cmd("new General Why lifetimes | Because\\nreasons");
    let new = psio::from_pssz::<args::new_topic>(&asked[0].body).unwrap();
    assert_eq!(
        (
            new.community,
            new.category,
            new.title.as_str(),
            new.text.as_str()
        ),
        (5, 1, "Why lifetimes", "Because\nreasons")
    );

    // What a community says of itself is set whole: the rest as it is.
    let asked = w.cmd("set name Crab People");
    let meta = psio::from_pssz::<args::set_meta>(&asked[0].body)
        .unwrap()
        .meta;
    assert_eq!(
        meta,
        api::Meta {
            name: "Crab People".into(),
            glyph: "R".into(),
            hue: 20,
            description: "Talk about it".into()
        }
    );

    let asked = w.cmd("access members-only invite-only members-invite");
    let policy = psio::from_pssz::<args::set_policy>(&asked[0].body).unwrap();
    assert_eq!(
        (
            policy.members_only,
            policy.invite_only,
            policy.members_invite
        ),
        (true, true, true)
    );

    let asked = w.cmd("silence @bob 3");
    let silence = psio::from_pssz::<args::silence>(&asked[0].body).unwrap();
    assert_eq!((silence.account.as_str(), silence.days), ("bob", 3));

    // An invite link: the answer is its secret, shown this once.
    let asked = w.cmd("link 3 7");
    let link = psio::from_pssz::<args::create_invite_link>(&asked[0].body).unwrap();
    assert_eq!((link.community, link.uses, link.days), (5, 3, 7));
    assert!(w.screen().contains("/c/rust/join#S3CR3T"), "{}", w.screen());
}

#[test]
fn notifications_are_marked_seen_and_the_screen_stays_live() {
    let mut w = world();
    let note = |seq: u32, kind: u8, seen: bool| api::Notification {
        community: 5,
        seq,
        kind,
        actor: who(2, "bob"),
        topic: 7,
        post: 2,
        time: 1,
        title: "Borrowing".into(),
        seen,
    };
    w.notes = vec![note(9, 1, false), note(8, 3, true)];
    w.mine = vec![api::Membership {
        community: 6,
        slug: "secret".into(),
        name: "The Lodge".into(),
        standing: 3,
        until: 86_400 * 365,
        ..api::Membership::default()
    }];
    let mut w = w.open();
    w.cmd("open rust");
    let asked = w.cmd("notes");
    assert_eq!(
        asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
        ["community", "notifications", "mark_seen"]
    );
    assert_eq!(
        psio::from_pssz::<args::mark_seen>(&asked[2].body)
            .unwrap()
            .community,
        5
    );
    let screen = w.screen();
    let (new, old) = (
        screen
            .find("● new @bob replied to you in “Borrowing” #2")
            .expect(&screen),
        screen.find("      @bob liked your post").expect(&screen),
    );
    assert!(new < old, "{screen}");

    // What this screen itself caused is not read again; a new notification is.
    assert!(w.event("local_changed", &(5u32,)).is_empty());
    assert_eq!(
        w.event("noticed", &(5u32,)),
        ["community", "notifications", "mark_seen"]
    );
    assert!(w.event("noticed", &(6u32,)).is_empty());

    // An open topic is read again when the plugin says it changed: that topic, here.
    w.key("Enter");
    assert!(w.screen().contains("#1 @alice"), "{}", w.screen());
    assert_eq!(
        w.event("changed", &(5u32, 7u32))[..3],
        ["community", "topic", "posts"]
    );
    assert!(w.event("changed", &(5u32, 8u32)).is_empty());
    assert!(w.event("changed", &(6u32, 0u32)).is_empty());
    assert!(
        w.event("local_changed", &(5u32,)).is_empty(),
        "reading it marked it read: not read again for that"
    );

    // The user's communities and invitations; a command there is about the selected one.
    let asked = w.cmd("mine");
    assert_eq!(asked[0].method, "my_communities");
    assert!(
        w.screen().contains("INVITED until 1971-01-01"),
        "{}",
        w.screen()
    );
    let asked = w.cmd("accept");
    assert_eq!(
        (
            asked[0].method.as_str(),
            psio::from_pssz::<args::accept_invite>(&asked[0].body)
                .unwrap()
                .community
        ),
        ("accept_invite", 6)
    );
    assert_eq!(w.event("membership_changed", &(6u32,)), ["my_communities"]);
}
