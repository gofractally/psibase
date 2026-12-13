//! Forum on a terminal: `forum`'s `/cli/cli.wasm`.
//!
//! A view holds no logic: it shows pages of what the client plugin
//! answers, asks for the next page with the cursor it was given, asks
//! again when the plugin says something changed, and turns keys and the
//! command line (`:`) into the plugin's commands. It calls only its own
//! app's plugin. `draw.rs` lays the state out and changes nothing.

mod draw;

use forum_client_api::{self as api, events::ApiHandler as EventsHandler};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Connection, Error, Page, PageInfo, Remote, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;

pub use draw::{clean, NAME};

/// What is on the screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Place {
    /// Every community, largest first.
    #[default]
    Directory,
    /// The user's communities and the invitations that wait.
    Mine,
    /// A community's front page and its topics (of one category, or 0: all).
    Community {
        category: u8,
    },
    Topic {
        id: u32,
    },
    Likes {
        topic: u32,
        post: u16,
    },
    Members,
    Member {
        account: String,
    },
    Notes,
    Review,
    Log,
}

impl Place {
    fn in_community(&self) -> bool {
        !matches!(self, Place::Directory | Place::Mine)
    }
}

/// A row of the list that is shown: what the plugin answered, as it is.
#[derive(Debug, Clone)]
pub enum Row {
    Community(api::Community),
    Mine(api::Membership),
    Topic(api::Topic),
    Post(api::Post),
    Liker(api::MemberRef),
    Member(api::Member),
    PostRef(api::PostRef),
    Note(api::Notification),
    Flag(api::Flag),
    Log(api::LogEntry),
}

#[derive(Default)]
pub struct Forum {
    screen: Option<Screen>,
    pub place: Place,
    /// The address of the community that is open.
    pub slug: String,
    back: Vec<(Place, String)>,
    pub here: Option<api::CommunityView>,
    pub topic: Option<api::Topic>,
    pub member: Option<(api::Member, api::Person)>,
    pub rows: Vec<Row>,
    /// The cursors of the rows shown, as the plugin gave them.
    pub info: PageInfo,
    pub loaded: bool,
    /// The rows are a list's end (`latest`), not its beginning.
    tail: bool,
    pub selected: usize,
    /// The first line of the screen, of all that is drawn.
    pub top: usize,
    /// Display names from Profiles, by account; never shown as accounts.
    pub names: BTreeMap<String, String>,
    /// The command line, while one is typed.
    pub input: Option<String>,
    pub message: String,
    pub failed: bool,
    pub help: bool,
    /// The highest post of the open topic the plugin was told was read.
    marked: u16,
    /// Which screen the answers that are awaited are for.
    gen: u64,
    loading: bool,
    again: bool,
}

thread_local! {
    static FORUM: RefCell<Forum> = RefCell::new(Forum::default());
}

fn with<R>(f: impl FnOnce(&mut Forum) -> R) -> R {
    FORUM.with(|w| f(&mut w.borrow_mut()))
}

/// The app's client plugin: the only thing a view may call.
fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

fn redraw() {
    with(|w| {
        if let Some(mut screen) = w.screen.take() {
            screen.draw(|frame| draw::forum(frame, w));
            w.screen = Some(screen);
        }
    });
}

/// A result, said: a failure is in the plugin's words.
fn say(result: Result<String>) {
    with(|w| match result {
        Ok(text) => {
            w.message = text;
            w.failed = false;
        }
        Err(error) => {
            w.message = error.text().to_string();
            w.failed = true;
        }
    });
    redraw();
}

fn hint() {
    let text = with(|w| {
        if w.help {
            "↑↓ scroll   any other key closes"
        } else if w.input.is_some() {
            "Enter do it   Esc cancel   (help: every command)"
        } else {
            match w.place {
                Place::Topic { .. } => "↑↓ a post   l like   r reply   m more   e earlier   : command   ? help   Esc back",
                Place::Directory | Place::Mine => "↑↓   Enter open   1 directory   2 yours   m more   : command   ? help   q leave",
                _ => "↑↓   Enter open   m more   n notifications   : command   ? help   Esc back",
            }
        }
    });
    term::client().hint(text.to_string());
}

// ---------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------

/// Which page is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// The beginning of what a screen shows, on arriving.
    Fresh,
    /// The end of it (a topic's latest posts).
    Tail,
    /// What is shown, once more: something changed.
    Again,
    /// The page after the last row, by the cursor that was given.
    More,
    /// The page before the first row, likewise.
    Earlier,
}

struct Plan {
    gen: u64,
    ask: Ask,
    place: Place,
    slug: String,
    community: u32,
    readable: bool,
    member_no: u32,
    page: Page,
}

#[derive(Default)]
struct Got {
    here: Option<api::CommunityView>,
    topic: Option<api::Topic>,
    member: Option<(api::Member, api::Person)>,
    rows: Connection<Row>,
}

impl Forum {
    /// The rows of one page: what fits, a post taking several lines.
    fn page_size(&self) -> u32 {
        let height = self.screen.as_ref().map_or(24, |s| s.size().1) as u32;
        match self.place {
            Place::Topic { .. } => (height / 4).clamp(5, 50),
            Place::Directory | Place::Community { .. } => (height / 2).clamp(5, 50),
            _ => height.saturating_sub(8).clamp(5, 100),
        }
    }

    fn plan(&mut self, ask: Ask) -> Option<Plan> {
        let size = self.page_size();
        let page = match ask {
            Ask::Fresh => Page::first(size),
            Ask::Tail => {
                // Whatever was awaited is of the list's beginning: nobody's now.
                self.gen += 1;
                Page::last(size)
            }
            Ask::Again | Ask::More | Ask::Earlier if self.loading => {
                // One read at a time: a change that arrives meanwhile is
                // read once more when this one returns.
                self.again |= ask == Ask::Again;
                return None;
            }
            Ask::Again => {
                // The same rows again, however many pages they came in.
                let shown = (self.rows.len() as u32).clamp(size, pcp::page::MAX_PAGE);
                if self.tail {
                    Page::last(shown)
                } else {
                    Page::first(shown)
                }
            }
            Ask::More if self.info.has_next_page => Page::after(size, self.info.end_cursor.clone()),
            Ask::Earlier if self.info.has_previous_page => {
                Page::before(size, self.info.start_cursor.clone())
            }
            Ask::More | Ask::Earlier => return None,
        };
        self.loading = true;
        Some(Plan {
            gen: self.gen,
            ask,
            place: self.place.clone(),
            slug: self.slug.clone(),
            community: self.here.as_ref().map_or(0, |h| h.community.id),
            readable: self.here.as_ref().is_some_and(|h| h.readable),
            member_no: self.member.as_ref().map_or(0, |(m, _)| m.no),
            page,
        })
    }

    fn apply(&mut self, plan: &Plan, got: Got) {
        if got.here.is_some() {
            self.here = got.here;
        }
        if got.topic.is_some() {
            self.topic = got.topic;
        }
        if got.member.is_some() {
            self.member = got.member;
        }
        let info = got.rows.page_info;
        let rows = got.rows.edges.into_iter().map(|e| e.node);
        match plan.ask {
            Ask::More => {
                self.rows.extend(rows);
                self.info.has_next_page = info.has_next_page;
                // A page may come back empty with more to follow: the
                // cursor that was given stays the one to go on from.
                if !info.end_cursor.is_empty() {
                    self.info.end_cursor = info.end_cursor;
                }
            }
            Ask::Earlier => {
                let before = self.rows.len();
                self.rows.splice(0..0, rows);
                self.selected += self.rows.len() - before;
                self.info.has_previous_page = info.has_previous_page;
                if !info.start_cursor.is_empty() {
                    self.info.start_cursor = info.start_cursor;
                }
            }
            Ask::Fresh | Ask::Tail | Ask::Again => {
                self.rows = rows.collect();
                self.info = info;
                self.tail = match plan.ask {
                    Ask::Again => self.tail,
                    ask => ask == Ask::Tail,
                };
                if plan.ask == Ask::Tail {
                    self.selected = self.rows.len().saturating_sub(1);
                }
            }
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.loaded = true;
    }
}

fn rows<T>(page: Connection<T>, row: impl FnMut(T) -> Row) -> Connection<Row> {
    page.map(row)
}

async fn fetch(plan: &Plan) -> Result<Got> {
    let p = plugin();
    let mut got = Got::default();
    let page = plan.page.clone();
    let heads = matches!(plan.ask, Ask::Fresh | Ask::Tail | Ask::Again);
    let (mut c, mut readable) = (plan.community, plan.readable);
    if plan.place.in_community() && heads {
        let Some(view) = p.community(plan.slug.clone()).await? else {
            return Err(Error::new(format!("there is no community /{}", plan.slug)));
        };
        (c, readable) = (view.community.id, view.readable);
        got.here = Some(view);
    }
    got.rows = match &plan.place {
        Place::Directory => rows(p.communities(page).await?, Row::Community),
        Place::Mine => rows(p.my_communities(page).await?, Row::Mine),
        // A community the user may not read: its front page says so, and
        // nothing more is asked.
        Place::Community { .. } if !readable => Connection::default(),
        Place::Community { category } => rows(p.topics(c, *category, page).await?, Row::Topic),
        Place::Topic { id } => {
            if heads {
                let Some(topic) = p.topic(c, *id).await? else {
                    return Err(Error::new(format!("there is no topic #{id} here")));
                };
                got.topic = Some(topic);
            }
            rows(p.posts(c, *id, page).await?, Row::Post)
        }
        Place::Likes { topic, post } => rows(p.likes(c, *topic, *post, page).await?, Row::Liker),
        Place::Members => rows(p.members(c, page).await?, Row::Member),
        Place::Member { account } => {
            let mut no = plan.member_no;
            if heads {
                let Some(member) = p.member(c, account.clone()).await? else {
                    return Err(Error::new(format!("{account} is not a member here")));
                };
                no = member.no;
                let person = p.person(account.clone()).await.unwrap_or_default();
                got.member = Some((member, person));
            }
            rows(p.member_posts(c, no, page).await?, Row::PostRef)
        }
        Place::Notes => rows(p.notifications(c, page).await?, Row::Note),
        Place::Review => rows(p.review_queue(c, page).await?, Row::Flag),
        Place::Log => rows(p.staff_log(c, page).await?, Row::Log),
    };
    Ok(got)
}

/// What reading a page tells the plugin, on the device (no transaction):
/// the topic is read up to the highest post shown; the notifications
/// were seen. And the display names of the posts' authors, from Profiles.
async fn after(plan: &Plan) {
    match &plan.place {
        Place::Topic { id } => {
            let (community, highest, unknown) = with(|w| {
                let posts = w.rows.iter().filter_map(|r| match r {
                    Row::Post(post) => Some(post),
                    _ => None,
                });
                let highest = posts.clone().map(|p| p.number).max().unwrap_or(0);
                let mut unknown: Vec<String> = Vec::new();
                for post in posts {
                    let account = &post.author.account;
                    if !account.is_empty()
                        && !w.names.contains_key(account)
                        && !unknown.contains(account)
                    {
                        unknown.push(account.clone());
                    }
                }
                let rise = highest > w.marked;
                if rise {
                    w.marked = highest;
                }
                (
                    w.here.as_ref().map_or(0, |h| h.community.id),
                    rise.then_some(highest),
                    unknown,
                )
            });
            if let Some(highest) = highest {
                let _ = plugin().mark_read(community, *id, highest).await;
            }
            for account in unknown {
                let name = plugin()
                    .person(account.clone())
                    .await
                    .map(|p| p.display_name)
                    .unwrap_or_default();
                with(|w| w.names.insert(account, name));
            }
        }
        Place::Notes if plan.ask != Ask::More => {
            let community = with(|w| w.here.as_ref().map_or(0, |h| h.community.id));
            let _ = plugin().mark_seen(community).await;
        }
        _ => {}
    }
}

async fn load(mut ask: Ask) {
    loop {
        let Some(plan) = with(|w| w.plan(ask)) else {
            return;
        };
        let result = fetch(&plan).await;
        let current = with(|w| {
            if w.gen != plan.gen {
                return None;
            }
            w.loading = false;
            match result {
                Ok(got) => w.apply(&plan, got),
                Err(error) => {
                    w.loaded = true;
                    w.message = error.text().to_string();
                    w.failed = true;
                }
            }
            Some(std::mem::take(&mut w.again))
        });
        // The user went elsewhere meanwhile: this answer is nobody's.
        let Some(again) = current else { return };
        redraw();
        after(&plan).await;
        redraw();
        if !again || with(|w| w.gen != plan.gen) {
            return;
        }
        ask = Ask::Again;
    }
}

/// Goes to a screen, of the community `slug` (empty: the one that is open).
async fn go(place: Place, slug: &str) {
    with(|w| {
        if w.loaded || !w.back.is_empty() {
            let from = (w.place.clone(), w.slug.clone());
            if from.0 != place || (!slug.is_empty() && slug != from.1) {
                w.back.push(from);
            }
        }
        w.arrive(place, slug);
    });
    hint();
    redraw();
    load(Ask::Fresh).await;
}

impl Forum {
    fn arrive(&mut self, place: Place, slug: &str) {
        if !slug.is_empty() && slug != self.slug {
            self.slug = slug.to_string();
            self.here = None;
        }
        if !matches!(place, Place::Topic { .. } | Place::Likes { .. }) {
            self.topic = None;
        }
        if !matches!(place, Place::Member { .. }) {
            self.member = None;
        }
        self.place = place;
        self.rows.clear();
        self.info = PageInfo::default();
        (self.loaded, self.tail, self.loading, self.again) = (false, false, false, false);
        (self.selected, self.top, self.marked) = (0, 0, 0);
        self.gen += 1;
    }
}

/// The screen before this one; `false` if there is none.
async fn back() -> bool {
    let went = with(|w| match w.back.pop() {
        Some((place, slug)) => {
            w.arrive(place, &slug);
            true
        }
        None => false,
    });
    if went {
        hint();
        redraw();
        load(Ask::Fresh).await;
    }
    went
}

/// Opens what the selected row is about.
async fn open_selected() {
    let target = with(|w| {
        let none = String::new();
        Some(match w.rows.get(w.selected)? {
            Row::Community(c) => (Place::Community { category: 0 }, c.slug.clone()),
            Row::Mine(m) => (Place::Community { category: 0 }, m.slug.clone()),
            Row::Topic(t) => (Place::Topic { id: t.id }, none),
            Row::PostRef(r) => (Place::Topic { id: r.topic }, none),
            Row::Note(n) => (Place::Topic { id: n.topic }, none),
            Row::Flag(f) => (Place::Topic { id: f.topic }, none),
            Row::Log(l) if l.topic != 0 => (Place::Topic { id: l.topic }, none),
            Row::Member(m) => (
                Place::Member {
                    account: m.account.clone(),
                },
                none,
            ),
            Row::Liker(m) if !m.account.is_empty() => (
                Place::Member {
                    account: m.account.clone(),
                },
                none,
            ),
            Row::Post(p) if p.likes > 0 => (
                Place::Likes {
                    topic: w.topic.as_ref()?.id,
                    post: p.number,
                },
                none,
            ),
            _ => return None,
        })
    });
    if let Some((place, slug)) = target {
        go(place, &slug).await;
    }
}

// ---------------------------------------------------------------------
// The command line
// ---------------------------------------------------------------------

pub const HELP: &[&str] = &[
    "READING",
    "  dir                         every community, largest first",
    "  mine                        your communities and the invitations that wait",
    "  open <community>            a community: what it is, its categories, its topics",
    "  topics [category]           its topics, latest first; of one category (number or name)",
    "  topic <id>                  a topic and its posts, in order",
    "  latest · earlier · more     a topic's last posts; the page before; the page after",
    "  likes [post]                who liked a post",
    "  members · member <account>  the members; a member and their posts",
    "  notes                       your notifications here, newest first",
    "  review · log                staff: the open flags; what staff did",
    "  back · refresh · help · q",
    "TAKING PART (in the community that is open)",
    "  join [secret]               join; with a link's secret where joining is by invitation",
    "  leave · accept · decline    leave; answer an invitation",
    "  new <category> <title> | <text>     a new topic (category 0: none)",
    "  reply [#post] [+account …] <text>   a reply; +account: a mention you mean",
    "  edit <post> <text>          change your post",
    "  retitle <title> · move <category>   change your topic",
    "  delete [post] · like [post] · unlike [post]",
    "  flag <post> spam|off-topic|inappropriate|other",
    "  In a text, \\n is a new line. A post without a number: the one selected.",
    "RUNNING A COMMUNITY",
    "  create <address> [members-only] [invite-only] [members-invite] <name>",
    "  set name|glyph|hue|description <value>",
    "  access public|members-only open|invite-only [members-invite|staff-invite]",
    "  category <1-32> <hue> all|staff <name> [| description] · rmcategory <1-32>",
    "  transfer <account>          hand the community on",
    "  invite <account> · link <uses> <days>      an invitation; an invite link",
    "  role <account> member|moderator|admin",
    "  silence <account> <days> · unsilence <account> · ban <account> · unban <account>",
    "  pin · unpin · close · reopen · unlist · relist      the open topic",
    "  hide [post] · show [post] · resolve [topic] [post]",
];

/// The start of a transaction's id, as a receipt shows it.
fn tx(id: String) -> String {
    format!("transaction {}…", id.chars().take(12).collect::<String>())
}

fn usage(text: &str) -> Error {
    Error::new(format!("usage: {text}"))
}

/// An account as it is typed: `alice` or `@alice`.
fn account_of(word: &str) -> String {
    word.trim_start_matches('@').to_string()
}

/// A text as it is typed on one line: `\n` is a new line.
fn text_of(typed: &str) -> String {
    typed.replace("\\n", "\n")
}

fn number<T: std::str::FromStr>(word: &str, what: &str) -> Result<T> {
    word.trim_start_matches('#')
        .parse()
        .map_err(|_| Error::new(format!("{word} is not {what}")))
}

impl Forum {
    /// The community a command is about: the one that is open, or on the
    /// lists of communities the one the selection is on.
    fn community(&self) -> Result<u32> {
        let chosen = match (self.place.in_community(), self.rows.get(self.selected)) {
            (true, _) => self.here.as_ref().map(|h| h.community.id),
            (false, Some(Row::Community(c))) => Some(c.id),
            (false, Some(Row::Mine(m))) => Some(m.community),
            _ => None,
        };
        chosen.ok_or_else(|| Error::new("open a community first: open <community>"))
    }

    /// The address of the community a screen is asked of: the one that is
    /// open, or on the lists of communities the one the selection is on.
    fn inside(&self) -> Result<String> {
        let chosen = match (self.place.in_community(), self.rows.get(self.selected)) {
            (false, Some(Row::Community(c))) => c.slug.clone(),
            (false, Some(Row::Mine(m))) => m.slug.clone(),
            _ => self.slug.clone(),
        };
        if chosen.is_empty() {
            return Err(Error::new("open a community first: open <community>"));
        }
        Ok(chosen)
    }

    fn open_topic(&self) -> Result<&api::Topic> {
        match (&self.place, &self.topic) {
            (Place::Topic { .. } | Place::Likes { .. }, Some(topic)) => Ok(topic),
            _ => Err(Error::new("open a topic first: topic <id>")),
        }
    }

    /// The post a command names, or the one the selection is on.
    fn post(&self, word: Option<&&str>) -> Result<u16> {
        match (word, self.rows.get(self.selected)) {
            (Some(word), _) => number(word, "a post's number"),
            (None, Some(Row::Post(post))) => Ok(post.number),
            _ => Err(Error::new("which post? give its number")),
        }
    }

    /// A category by its number or its name; 0 is none.
    fn category(&self, word: &str) -> Result<u8> {
        if let Ok(id) = word.parse::<u8>() {
            return Ok(id);
        }
        let categories = self.here.iter().flat_map(|h| h.categories.iter());
        categories
            .into_iter()
            .find(|c| c.name.eq_ignore_ascii_case(word))
            .map(|c| c.id)
            .ok_or_else(|| Error::new(format!("there is no category {word} here")))
    }
}

/// Does a command. `Some`: something was done, and what is said of it;
/// `None`: a screen was gone to.
async fn command(cmd: &str, rest: &str, words: &[&str]) -> Result<Option<String>> {
    let p = plugin();
    let community = || with(|w| w.community());
    let topic = || with(|w| w.open_topic().cloned());
    let post = |word: Option<&&str>| with(|w| w.post(word));
    let inside = || with(|w| w.inside());
    let done = |what: &str, id: String| -> Result<Option<String>> {
        Ok(Some(format!("{what}  ·  {}", tx(id))))
    };
    match (cmd, words) {
        // ---- reading ----
        ("dir" | "directory", _) => go(Place::Directory, "").await,
        ("mine", _) => go(Place::Mine, "").await,
        ("open", [slug]) => {
            let slug = slug.trim_start_matches('/').trim_start_matches("c/");
            go(Place::Community { category: 0 }, slug).await
        }
        ("open", _) => return Err(usage("open <community>")),
        ("topics", _) => {
            let slug = inside()?;
            let category = match words {
                [] => 0,
                _ => with(|w| w.category(rest))?,
            };
            go(Place::Community { category }, &slug).await
        }
        ("topic", [id]) => {
            go(
                Place::Topic {
                    id: number(id, "a topic's number")?,
                },
                &inside()?,
            )
            .await
        }
        ("topic", _) => return Err(usage("topic <id>")),
        ("latest" | "end", _) => {
            topic()?;
            load(Ask::Tail).await
        }
        ("earlier", _) => load(Ask::Earlier).await,
        ("more", _) => load(Ask::More).await,
        ("refresh", _) => load(Ask::Again).await,
        ("likes", _) => {
            let (topic, post) = (topic()?.id, post(words.first())?);
            go(Place::Likes { topic, post }, "").await
        }
        ("members", _) => go(Place::Members, &inside()?).await,
        ("member", [account]) => {
            go(
                Place::Member {
                    account: account_of(account),
                },
                &inside()?,
            )
            .await
        }
        ("member", _) => return Err(usage("member <account>")),
        ("notes" | "notifications", _) => go(Place::Notes, &inside()?).await,
        ("review", _) => go(Place::Review, &inside()?).await,
        ("log", _) => go(Place::Log, &inside()?).await,
        ("back", _) => {
            back().await;
        }
        ("help" | "?", _) => with(|w| (w.help, w.top) = (true, 0)),
        ("q" | "quit", _) => term::client().quit(),

        // ---- a community ----
        ("create", [slug, said @ ..]) => {
            let policy = ["members-only", "invite-only", "members-invite"];
            let flags = said.iter().take_while(|word| policy.contains(word)).count();
            let name = said[flags..].join(" ");
            if name.is_empty() {
                return Err(usage(
                    "create <address> [members-only] [invite-only] [members-invite] <name>",
                ));
            }
            let has = |flag: &str| said[..flags].contains(&flag);
            let glyph = name
                .chars()
                .next()
                .map(|c| c.to_uppercase().collect::<String>())
                .unwrap_or_default();
            let meta = api::Meta {
                name,
                glyph,
                hue: 210,
                description: String::new(),
            };
            let id = p
                .create_community(
                    slug.to_string(),
                    meta,
                    has(policy[0]),
                    has(policy[1]),
                    has(policy[2]),
                )
                .await?;
            say(Ok(format!("Created /{slug}  ·  {}", tx(id))));
            go(Place::Community { category: 0 }, slug).await;
        }
        ("set", [field, _, ..]) => {
            let value = rest[field.len()..].trim().to_string();
            let Some(now) = with(|w| w.here.as_ref().map(|h| h.community.clone())) else {
                return Err(Error::new("open a community first: open <community>"));
            };
            // What the community says of itself now, with the one thing changed.
            let mut meta = api::Meta {
                name: now.name,
                glyph: now.glyph,
                hue: now.hue,
                description: now.description,
            };
            match *field {
                "name" => meta.name = value,
                "glyph" => meta.glyph = value,
                "hue" => meta.hue = number(&value, "a hue (0 to 359)")?,
                "description" => meta.description = text_of(&value),
                _ => return Err(usage("set name|glyph|hue|description <value>")),
            }
            return done("Saved", p.set_meta(now.id, meta).await?);
        }
        ("set", _) => return Err(usage("set name|glyph|hue|description <value>")),
        (
            "access",
            [read @ ("public" | "members-only"), join @ ("open" | "invite-only"), invite @ ..],
        ) => {
            let members_invite =
                match invite {
                    [] | ["staff-invite"] => false,
                    ["members-invite"] => true,
                    _ => return Err(usage(
                        "access public|members-only open|invite-only [members-invite|staff-invite]",
                    )),
                };
            return done(
                "Saved",
                p.set_policy(
                    community()?,
                    *read == "members-only",
                    *join == "invite-only",
                    members_invite,
                )
                .await?,
            );
        }
        ("access", _) => {
            return Err(usage(
                "access public|members-only open|invite-only [members-invite|staff-invite]",
            ))
        }
        ("category", [id, hue, who @ ("all" | "staff"), _, ..]) => {
            let said = words[3..].join(" ");
            let (name, description) = said.split_once('|').unwrap_or((&said, ""));
            let (id, hue) = (
                number(id, "a category's number (1 to 32)")?,
                number(hue, "a hue (0 to 359)")?,
            );
            return done(
                "Saved",
                p.set_category(
                    community()?,
                    id,
                    name.trim().to_string(),
                    description.trim().to_string(),
                    hue,
                    *who == "staff",
                )
                .await?,
            );
        }
        ("category", _) => {
            return Err(usage(
                "category <1-32> <hue> all|staff <name> [| description]",
            ))
        }
        ("rmcategory", [id]) => {
            return done(
                "Removed",
                p.remove_category(community()?, number(id, "a category's number")?)
                    .await?,
            )
        }
        ("transfer", [to]) => {
            return done(
                "Handed on",
                p.transfer_ownership(community()?, account_of(to)).await?,
            )
        }

        // ---- joining ----
        ("join", []) => return done("Joined", p.join(community()?).await?),
        ("join", [secret]) => {
            return done(
                "Joined",
                p.join_with_link(community()?, secret.to_string()).await?,
            )
        }
        ("leave", []) => return done("Left", p.leave(community()?).await?),
        ("invite", [account]) => {
            return done(
                "Invited",
                p.invite(community()?, account_of(account)).await?,
            )
        }
        ("accept", []) => return done("Joined", p.accept_invite(community()?).await?),
        ("decline", []) => return done("Declined", p.decline_invite(community()?).await?),
        ("link", [uses, days]) => {
            // The command's answer is the link's secret: shown once, kept nowhere.
            let secret = p
                .create_invite_link(
                    community()?,
                    number(uses, "a number of uses")?,
                    number(days, "a number of days")?,
                )
                .await?;
            let slug = with(|w| w.slug.clone());
            return Ok(Some(format!("The link: /c/{slug}/join#{secret}   (here: join {secret})   It is shown this once.")));
        }
        ("link", _) => return Err(usage("link <uses> <days>")),

        // ---- people ----
        ("role", [account, role]) => {
            let role = match *role {
                "member" => 0,
                "moderator" => 1,
                "admin" => 2,
                _ => return Err(usage("role <account> member|moderator|admin")),
            };
            return done(
                "Saved",
                p.set_role(community()?, account_of(account), role).await?,
            );
        }
        ("role", _) => return Err(usage("role <account> member|moderator|admin")),
        ("silence", [account, days]) => {
            return done(
                "Silenced",
                p.silence(
                    community()?,
                    account_of(account),
                    number(days, "a number of days")?,
                )
                .await?,
            )
        }
        ("silence", _) => return Err(usage("silence <account> <days>")),
        ("unsilence", [account]) => {
            return done(
                "The silence is ended",
                p.silence(community()?, account_of(account), 0).await?,
            )
        }
        ("ban", [account]) => {
            return done("Banned", p.ban(community()?, account_of(account)).await?)
        }
        ("unban", [account]) => {
            return done(
                "Unbanned",
                p.unban(community()?, account_of(account)).await?,
            )
        }

        // ---- writing ----
        ("new", [category, _, ..]) => {
            let Some((title, text)) = rest[category.len()..].split_once('|') else {
                return Err(usage("new <category> <title> | <text>"));
            };
            let category = with(|w| w.category(category))?;
            return done(
                "Posted",
                p.new_topic(
                    community()?,
                    category,
                    title.trim().to_string(),
                    text_of(text.trim()),
                )
                .await?,
            );
        }
        ("new", _) => return Err(usage("new <category> <title> | <text>")),
        ("reply", [_, ..]) => {
            let topic = topic()?.id;
            // What comes before the text: the post answered, the accounts meant.
            let (mut reply_to, mut mentions, mut text) = (0u16, Vec::new(), rest);
            loop {
                let (word, after) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
                match word.strip_prefix('#').map(|n| n.parse::<u16>()) {
                    Some(Ok(n)) if reply_to == 0 && mentions.is_empty() => reply_to = n,
                    _ => match word.strip_prefix('+').filter(|name| !name.is_empty()) {
                        Some(name) => mentions.push(account_of(name)),
                        None => break,
                    },
                }
                text = after.trim_start();
            }
            if text.is_empty() {
                return Err(usage("reply [#post] [+account …] <text>"));
            }
            return done(
                "Posted",
                p.reply(community()?, topic, reply_to, mentions, text_of(text))
                    .await?,
            );
        }
        ("reply", _) => return Err(usage("reply [#post] [+account …] <text>")),
        ("edit", [number, _, ..]) => {
            let text = text_of(rest[number.len()..].trim());
            return done(
                "Saved",
                p.edit_post(community()?, topic()?.id, post(Some(number))?, text)
                    .await?,
            );
        }
        ("edit", _) => return Err(usage("edit <post> <text>")),
        ("retitle", [_, ..]) => {
            let topic = topic()?;
            return done(
                "Saved",
                p.edit_topic(community()?, topic.id, rest.to_string(), topic.category)
                    .await?,
            );
        }
        ("retitle", _) => return Err(usage("retitle <title>")),
        ("move", [_, ..]) => {
            let (topic, category) = (topic()?, with(|w| w.category(rest))?);
            return done(
                "Moved",
                p.edit_topic(community()?, topic.id, topic.title, category)
                    .await?,
            );
        }
        ("move", _) => return Err(usage("move <category>")),
        ("delete", [] | [_]) => {
            return done(
                "Deleted",
                p.delete_post(community()?, topic()?.id, post(words.first())?)
                    .await?,
            )
        }
        ("like", [] | [_]) => {
            return done(
                "Liked",
                p.like(community()?, topic()?.id, post(words.first())?, true)
                    .await?,
            )
        }
        ("unlike", [] | [_]) => {
            return done(
                "Like taken back",
                p.like(community()?, topic()?.id, post(words.first())?, false)
                    .await?,
            )
        }
        ("flag", [number, reason]) => {
            let reason = match *reason {
                "spam" => 1,
                "off-topic" => 2,
                "inappropriate" => 3,
                "other" => 4,
                _ => return Err(usage("flag <post> spam|off-topic|inappropriate|other")),
            };
            return done(
                "Flagged for the staff",
                p.flag(community()?, topic()?.id, post(Some(number))?, reason)
                    .await?,
            );
        }
        ("flag", _) => return Err(usage("flag <post> spam|off-topic|inappropriate|other")),

        // ---- staff ----
        ("pin" | "unpin" | "close" | "reopen" | "unlist" | "relist", []) => {
            // The topic's three marks as they are, with the one changed.
            let topic = topic()?;
            let (mut pinned, mut closed, mut unlisted) =
                (topic.pinned, topic.closed, topic.unlisted);
            match cmd {
                "pin" | "unpin" => pinned = cmd == "pin",
                "close" | "reopen" => closed = cmd == "close",
                _ => unlisted = cmd == "unlist",
            }
            return done(
                "Saved",
                p.set_topic_flags(community()?, topic.id, pinned, closed, unlisted)
                    .await?,
            );
        }
        ("hide", [] | [_]) => {
            return done(
                "Hidden",
                p.hide_post(community()?, topic()?.id, post(words.first())?, true)
                    .await?,
            )
        }
        ("show", [] | [_]) => {
            return done(
                "Shown again",
                p.hide_post(community()?, topic()?.id, post(words.first())?, false)
                    .await?,
            )
        }
        ("resolve", [topic, number]) => {
            return done(
                "Resolved",
                p.resolve_flags(
                    community()?,
                    self::number(topic, "a topic's number")?,
                    post(Some(number))?,
                )
                .await?,
            );
        }
        ("resolve", [] | [_]) => {
            // On the review queue: the flag the selection is on.
            let flagged = with(|w| -> Result<(u32, u16)> {
                match (words.first(), w.rows.get(w.selected)) {
                    (None, Some(Row::Flag(flag))) => Ok((flag.topic, flag.post)),
                    (word, _) => Ok((w.open_topic()?.id, w.post(word)?)),
                }
            })?;
            return done(
                "Resolved",
                p.resolve_flags(community()?, flagged.0, flagged.1).await?,
            );
        }
        _ => {
            return Err(Error::new(format!(
                "{cmd}: no such command here, or not written so (help lists them)"
            )))
        }
    }
    Ok(None)
}

async fn line(text: String) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let (cmd, rest) = text
        .split_once(char::is_whitespace)
        .map_or((text, ""), |(cmd, rest)| (cmd, rest.trim()));
    let words: Vec<&str> = rest.split_whitespace().collect();
    match command(cmd, rest, &words).await {
        Ok(Some(said)) => {
            say(Ok(said));
            load(Ask::Again).await;
        }
        Ok(None) => {
            hint();
            redraw();
        }
        Err(error) => say(Err(error)),
    }
}

// ---------------------------------------------------------------------
// Keys and events
// ---------------------------------------------------------------------

pub struct View;

/// Moves the selection, and asks for the next page at the list's end.
async fn step(by: isize) {
    let more = with(|w| {
        let last = w.rows.len().saturating_sub(1);
        let at_end = w.selected == last && by > 0;
        w.selected = w.selected.saturating_add_signed(by).min(last);
        at_end && w.info.has_next_page
    });
    if more {
        load(Ask::More).await;
    }
}

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|w| match &mut w.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                w.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            hint();
            load(Ask::Fresh).await;
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // Forum asks nothing of the user for another app.
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
        if with(|w| w.help) {
            with(|w| match code {
                "Up" => w.top = w.top.saturating_sub(1),
                "Down" => w.top = (w.top + 1).min(HELP.len().saturating_sub(1)),
                _ => (w.help, w.top) = (false, 0),
            });
            hint();
            redraw();
            return Ok(());
        }
        if with(|w| w.input.is_some()) {
            match code {
                "Esc" => with(|w| w.input = None),
                "Enter" => {
                    let text = with(|w| w.input.take()).unwrap_or_default();
                    hint();
                    redraw();
                    line(text).await;
                    return Ok(());
                }
                "Backspace" => with(|w| {
                    if let Some(input) = &mut w.input {
                        input.pop();
                    }
                }),
                c if c.chars().count() == 1 && !key.ctrl => with(|w| {
                    if let Some(input) = &mut w.input {
                        input.push_str(c);
                    }
                }),
                _ => {}
            }
            hint();
            redraw();
            return Ok(());
        }
        // A row pointed at: selected; pointed at again: opened.
        if let Some(row) = code
            .strip_prefix("row:")
            .and_then(|row| row.parse::<usize>().ok())
        {
            if with(|w| {
                std::mem::replace(&mut w.selected, row.min(w.rows.len().saturating_sub(1))) == row
            }) {
                open_selected().await;
            }
            redraw();
            return Ok(());
        }
        let in_topic = with(|w| matches!(w.place, Place::Topic { .. }));
        match code {
            ":" => with(|w| {
                w.input = Some(String::new());
                w.message.clear();
            }),
            "?" => with(|w| (w.help, w.top) = (true, 0)),
            "q" => term::client().quit(),
            "Esc" | "Backspace" | "Left" => {
                if !back().await && code == "Esc" {
                    term::client().quit();
                }
            }
            "Up" | "k" => step(-1).await,
            "Down" | "j" => step(1).await,
            "PageUp" => step(-5).await,
            "PageDown" => step(5).await,
            "Enter" | "Right" => open_selected().await,
            "m" => load(Ask::More).await,
            "1" => go(Place::Directory, "").await,
            "2" => go(Place::Mine, "").await,
            "n" => line("notes".to_string()).await,
            "e" if in_topic => load(Ask::Earlier).await,
            "G" | "End" if in_topic => load(Ask::Tail).await,
            "l" if in_topic => {
                // The like of the post the selection is on: put, or taken back.
                let liked = with(|w| match w.rows.get(w.selected) {
                    Some(Row::Post(post)) => Some(post.liked),
                    _ => None,
                });
                if let Some(liked) = liked {
                    line(if liked { "unlike" } else { "like" }.to_string()).await;
                }
            }
            "r" if in_topic => with(|w| {
                // A reply to the post the selection is on, to be written.
                let to = match w.rows.get(w.selected) {
                    Some(Row::Post(post)) if post.number > 1 => format!("#{} ", post.number),
                    _ => String::new(),
                };
                w.input = Some(format!("reply {to}"));
            }),
            _ => {}
        }
        hint();
        redraw();
        Ok(())
    }

    async fn mouse(&self, mouse: Mouse) -> Result<()> {
        match mouse.kind.as_str() {
            "scroll-up" => step(-1).await,
            "scroll-down" => step(1).await,
            _ => return Ok(()),
        }
        redraw();
        Ok(())
    }
}

/// The plugin said something changed: what is shown is asked for again,
/// where it can be about that. Nothing is folded in here.
async fn changed(about: impl FnOnce(&Forum, bool) -> bool, community: u32) {
    let shows = with(|w| {
        // 0: the plugin does not say which community.
        let here = community == 0 || w.here.as_ref().is_some_and(|h| h.community.id == community);
        w.loaded && about(w, here)
    });
    if shows {
        load(Ask::Again).await;
    }
}

impl EventsHandler for View {
    async fn changed(&self, community: u32, topic: u32) -> Result<()> {
        let about = |w: &Forum, here: bool| match &w.place {
            Place::Directory => true,
            Place::Mine => false,
            Place::Topic { id } | Place::Likes { topic: id, .. } => {
                here && (topic == 0 || topic == *id)
            }
            _ => here,
        };
        changed(about, community).await;
        Ok(())
    }

    async fn noticed(&self, community: u32) -> Result<()> {
        let about = |w: &Forum, here: bool| match &w.place {
            Place::Mine => true,
            Place::Notes | Place::Community { .. } => here,
            _ => false,
        };
        changed(about, community).await;
        Ok(())
    }

    async fn membership_changed(&self, community: u32) -> Result<()> {
        changed(|w, here| !w.place.in_community() || here, community).await;
        Ok(())
    }

    async fn settings_changed(&self, community: u32) -> Result<()> {
        changed(|w, here| !w.place.in_community() || here, community).await;
        Ok(())
    }

    async fn local_changed(&self, community: u32) -> Result<()> {
        // Read marks show on the list of topics, what was not seen on the
        // user's communities. An open topic and the notifications are what
        // MADE the change: they are not read again for it (the marks of
        // what was new stay on the screen that showed it).
        let about = |w: &Forum, here: bool| match &w.place {
            Place::Mine => true,
            Place::Community { .. } => here,
            _ => false,
        };
        changed(about, community).await;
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
            api::events::api_dispatch(&View, &m.method, &m.body).await
        }
    },
}
