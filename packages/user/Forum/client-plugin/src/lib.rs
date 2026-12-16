//! Forum's client plugin: `forum`'s `/client/client-plugin.wasm`.
//!
//! The app's whole client side, the same bytes under any client. A view
//! draws what these calls return and sends what the user does.
//!
//! - [`answers`]: the one module of query text and answer parsing. Every
//!   read is one query of the app's query service; a list is the service's
//!   connection, with the service's cursors.
//! - [`body`]: a post's text is compressed here (Brotli, kept only where it
//!   is smaller) before a transaction is built, and decompressed here, to at
//!   most its stated length.
//! - Here: the interface's methods, the tables kept on the device (read
//!   marks, drafts, the last notification seen), and the service's four
//!   live events, told on to the views.
//!
//! Only this app's own view is answered, but for `card`.

pub use forum_client_api as api;

pub mod answers;
pub mod body;
pub mod markdown;

/// A plugin has one thread and no scheduler to yield to. The Markdown cleaner's interned names sit behind a lock that
/// would yield to the system if another thread held it; none can. Defining the C library's `sched_yield` here keeps
/// the system's own out of the module, and with it an import no host of client plugins provides.
#[cfg(target_os = "wasi")]
#[no_mangle]
pub extern "C" fn sched_yield() -> i32 {
    0
}

use api::{events, ApiHandler};
use forum_core::events as wire;
use forum_core::rows::{category_flag, policy, standing, topic_flag};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, table, Connection, Error, Notify, Page, Remote, Result,
    Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

// ---------------------------------------------------------------------
// On the device

/// The highest post of a topic the user has seen on this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ReadMark {
    pub user: String,
    pub community: u32,
    pub topic: u32,
    pub post: u16,
}
table!(ReadMark, persistent, (String, u32, u32), |row| (
    row.user.clone(),
    row.community,
    row.topic
));

/// The last notification of a community the user has seen on this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Seen {
    pub user: String,
    pub community: u32,
    pub seq: u32,
}
table!(Seen, persistent, (String, u32), |row| (
    row.user.clone(),
    row.community
));

/// What the user was writing: a reply to `topic`, or (topic 0) a new topic.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Draft {
    pub user: String,
    pub community: u32,
    pub topic: u32,
    pub title: String,
    pub text: String,
    /// When it was saved: seconds since 1970.
    pub saved: u64,
}
table!(Draft, persistent, (String, u32, u32), |row| (
    row.user.clone(),
    row.community,
    row.topic
));

// ---------------------------------------------------------------------
// In memory

/// For how long what Profiles said of an account is answered from here.
const PERSON_FRESH_MS: u64 = 60_000;
/// For how long Profiles is not asked again after it refused: a page of
/// posts asks for many accounts at once, and one refusal answers them all.
const REFUSED_MS: u64 = 30_000;
/// The staff a community's front page shows.
const STAFF_ROWS: u32 = 50;

/// Whether Profiles has been asked in this instance, and has answered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Asked {
    #[default]
    Not,
    /// The first question is out: the others wait for its answer.
    First,
    Answered,
}

#[derive(Default)]
struct State {
    /// The subscription to the service's events was started.
    started: bool,
    people: BTreeMap<String, (api::Person, u64)>,
    /// Profiles refused at this time (ms); 0: it did not.
    refused_at: u64,
    /// See [`first_of_profiles`].
    profiles: Asked,
    /// The `person` calls that wait for the first answer of Profiles.
    waiting: Vec<Waker>,
    /// The number of each community an answer named, by its address: a
    /// community that was listed or opened before is read in one query
    /// ([`Forum::community`]). A number never changes; a hint all the same.
    ids: BTreeMap<String, u32>,
    /// The communities the user is a member of, as `my_communities` last
    /// answered (the user, their numbers): the next one asks for their
    /// newest notifications in the same query.
    mine: (String, Vec<u32>),
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

struct Forum;

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new("this is for the Forum app's own view"));
    }
    Ok(())
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

/// The user, for a command or a read that is the user's own: asked by this
/// app's own view, of somebody who is signed in.
fn me() -> Result<String> {
    own_view_only()?;
    signed_in()
}

fn account(name: &str) -> Result<AccountNumber> {
    AccountNumber::from_exact(name).map_err(|_| Error::new(format!("{name} is not an account")))
}

fn now_seconds() -> u64 {
    pcp::now_ms() / 1000
}

// ---------------------------------------------------------------------
// Reading

/// One query of the app's query service: its data and the block it was
/// read at (0 if the node did not say). `whole`: a field the service
/// could not answer (a refusal) is the failure of the whole query;
/// otherwise such a field is null and the rest stands.
///
/// The text is GraphQL ([`answers`]) and so is the answer. How it travels
/// is the host's: the forum's query service takes compiled queries (pql)
/// only, and the host compiles this text for it.
async fn ask(fields: String, whole: bool) -> Result<(Value, u32)> {
    let read = host::read(format!("query {{ {fields} }}")).await?;
    let block = read.block.as_ref().map_or(0, |block| block.number);
    Ok((answers::data(&read.body, whole)?, block))
}

/// Each topic of a page with how far the user has read it on this device.
async fn with_marks(user: &str, community: u32, topics: &mut [&mut api::Topic]) -> Result<()> {
    if user.is_empty() {
        return Ok(());
    }
    for topic in topics.iter_mut() {
        if let Some(mark) = Table::<ReadMark>::new()
            .get(&(user.to_string(), community, topic.id))
            .await?
        {
            topic.read = mark.post;
        }
    }
    Ok(())
}

async fn seen_to(user: &str, community: u32) -> Result<u32> {
    Ok(Table::<Seen>::new()
        .get(&(user.to_string(), community))
        .await?
        .map_or(0, |row| row.seq))
}

/// Whether a place in a community is a member's (not an invitation, not a ban).
fn is_member(standing: u8) -> bool {
    standing == standing::OK || standing == standing::SILENCED
}

/// The communities of a page of memberships the user is a member of.
fn joined(memberships: &[api::Membership]) -> Vec<u32> {
    memberships
        .iter()
        .filter(|m| is_member(m.standing))
        .map(|m| m.community)
        .collect()
}

/// `unseen` of each membership, from the newest notifications of its
/// community (`data`: the answer to [`answers::newest_seqs`]) and what this
/// device has seen.
async fn with_unseen(
    user: &str,
    data: &Value,
    memberships: &mut [&mut api::Membership],
) -> Result<()> {
    for membership in memberships.iter_mut().filter(|m| is_member(m.standing)) {
        let seen = seen_to(user, membership.community).await?;
        membership.unseen = answers::unseen(&answers::seqs(data, membership.community), seen);
    }
    Ok(())
}

fn remember(slug: &str, id: u32) {
    STATE.with(|s| s.borrow_mut().ids.insert(slug.to_string(), id));
}

/// Resolves when no first question of Profiles is out (see [`first_of_profiles`]).
struct ProfilesAnswered;

impl Future for ProfilesAnswered {
    type Output = ();
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if s.profiles == Asked::First {
                s.waiting.push(context.waker().clone());
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
    }
}

/// A page of posts asks for every account on it at once, and each is a call
/// of its own to the Profiles plugin. The FIRST of an instance goes alone
/// and the others wait for its answer:
///
/// - until Profiles' plugin is loaded the broker holds what is sent to it,
///   and it holds at most 64 calls: the 65th account of a first page would
///   be refused, and a refusal is taken for Profiles' own "no";
/// - while the user has not decided whether Forum may read profiles, each
///   call that reaches Profiles is a request of its own waiting there: one
///   is enough;
/// - the first request to Profiles' query service is preceded by the
///   browser's question whether it may be sent (a preflight), and every
///   request sent before that is answered has one of its own. After the
///   first answer the rest are one request each.
///
/// True: this call is the first and must call [`profiles_answered`] when
/// Profiles has answered it.
async fn first_of_profiles() -> bool {
    let first = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let first = s.profiles == Asked::Not;
        if first {
            s.profiles = Asked::First;
        }
        first
    });
    if !first {
        ProfilesAnswered.await;
    }
    first
}

/// The first question of Profiles was answered (`ok`), or refused: then the
/// next one asked is a first again.
fn profiles_answered(ok: bool) {
    let waiting = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.profiles = if ok { Asked::Answered } else { Asked::Not };
        std::mem::take(&mut s.waiting)
    });
    for waker in waiting {
        waker.wake();
    }
}

// ---------------------------------------------------------------------
// Commands

/// One transaction of one action of the service. Its id.
async fn act(method: &str, data: Vec<u8>) -> Result<String> {
    let mut transaction = host::transaction();
    transaction.add(method, data);
    Ok(transaction.submit().await?.id)
}

/// The body a transaction carries for `text`; refused here, before any
/// transaction is built, if it is too long.
fn stored(text: &str) -> Result<body::Stored> {
    body::pack(text).map_err(Error::new)
}

fn policy_flags(members_only: bool, invite_only: bool, members_invite: bool) -> u8 {
    (if members_only {
        policy::MEMBERS_ONLY
    } else {
        0
    }) | (if invite_only { policy::INVITE_ONLY } else { 0 })
        | (if members_invite {
            policy::MEMBERS_INVITE
        } else {
            0
        })
}

/// 32 bytes of the host's randomness. A module built for WASI has it from
/// `random_get`, which every host of client plugins gives (the terminal
/// client's is the system's generator, a browser's `crypto.getRandomValues`).
#[cfg(target_os = "wasi")]
fn random_secret() -> Result<[u8; body::SECRET]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; body::SECRET];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

/// (Not as a module: the native tests.)
#[cfg(not(target_os = "wasi"))]
fn random_secret() -> Result<[u8; body::SECRET]> {
    use std::io::Read;
    let mut bytes = [0u8; body::SECRET];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

/// The draft is not needed any more: what it was for was sent.
async fn drop_draft(user: &str, community: u32, topic: u32) {
    let key = (user.to_string(), community, topic);
    if let Ok(Some(_)) = Table::<Draft>::new().get(&key).await {
        if Table::<Draft>::new().erase(&key).await.is_ok() {
            emit().local_changed(community);
        }
    }
}

// ---------------------------------------------------------------------
// The service's live events

/// What one of the service's events says to the views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    Changed(u32, u32),
    Noticed(u32),
    Membership(u32),
    Settings(u32),
}

/// An event's body as a subscriber is sent it: what it says, if it is one
/// of `service`'s four.
pub fn told(body: &[u8], service: u64) -> Option<Told> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    Some(match index {
        wire::index::CHANGED => {
            let event = psio::from_pssz::<wire::Changed>(data).ok()?;
            Told::Changed(event.community, event.topic)
        }
        wire::index::NOTICED => {
            Told::Noticed(psio::from_pssz::<wire::Noticed>(data).ok()?.community)
        }
        wire::index::MEMBERSHIP => {
            Told::Membership(psio::from_pssz::<wire::Membership>(data).ok()?.community)
        }
        wire::index::SETTINGS => {
            Told::Settings(psio::from_pssz::<wire::Settings>(data).ok()?.community)
        }
        _ => return None,
    })
}

fn tell(told: Told) {
    match told {
        Told::Changed(community, topic) => emit().changed(community, topic),
        Told::Noticed(community) => emit().noticed(community),
        Told::Membership(community) => emit().membership_changed(community),
        Told::Settings(community) => emit().settings_changed(community),
    }
}

/// Follows the service's events for as long as the instance lives. The
/// subscription's query asks for nothing that is kept: what a view shows
/// it reads when it shows it, and reads again when an event names it.
async fn follow() -> Result<()> {
    let service = account(api::SERVICE)?.value;
    loop {
        let mut heard = false;
        let mut updates = host::subscribe("query { pulse(community: 0) }");
        while let Some(update) = updates.next().await {
            let Ok(update) = update else { break };
            heard = true;
            for body in &update.events {
                if let Some(told) = told(body, service) {
                    tell(told);
                }
            }
        }
        // Subscribed again at once: the host holds the next subscription
        // until the node can be asked. One that ended before it said
        // anything (a host that does not hold it) is not asked for in a loop.
        if !heard {
            let _ = host::sleep(2_000).await;
        }
    }
}

// ---------------------------------------------------------------------
// The interface

impl ApiHandler for Forum {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(Error::new("only the broker signs a plugin in"));
        }
        let first = STATE.with(|s| !std::mem::replace(&mut s.borrow_mut().started, true));
        if first {
            pcp::spawn(follow());
        }
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card {
            title: "Forum".to_string(),
            ..Default::default()
        };
        let user = host::user();
        if user.is_empty() {
            card.lines.push("Sign in to join a community".to_string());
            return Ok(card);
        }
        let asked = answers::paged(
            "myCommunities",
            &format!("user: {}", answers::quoted(&user)),
            &Page::first(50),
            answers::MEMBERSHIP,
        );
        let (data, block) = ask(asked, true).await?;
        let mine = answers::page(
            &data,
            "myCommunities",
            block,
            |row: answers::MembershipRow| api::Membership::from(row),
        )?;
        let invited = mine
            .nodes()
            .filter(|m| m.standing == standing::INVITED)
            .count();
        let joined = mine.nodes().filter(|m| is_member(m.standing)).count();
        card.lines.push(match joined {
            0 => "You are in no community yet".to_string(),
            1 => "You are in 1 community".to_string(),
            n => format!("You are in {n} communities"),
        });
        match invited {
            0 => {}
            1 => card.notice = "1 invitation waits for you".to_string(),
            n => card.notice = format!("{n} invitations wait for you"),
        }
        Ok(card)
    }

    // ---- reading ----

    async fn communities(&self, page: Page) -> Result<Connection<api::Community>> {
        own_view_only()?;
        let (data, block) = ask(
            answers::paged("communities", "", &page, answers::COMMUNITY),
            true,
        )
        .await?;
        let listed: Connection<api::Community> =
            answers::page(&data, "communities", block, |row: answers::CommunityRow| {
                row.into()
            })?;
        for edge in &listed.edges {
            remember(&edge.node.slug, edge.node.id);
        }
        Ok(listed)
    }

    async fn my_communities(&self, page: Page) -> Result<Connection<api::Membership>> {
        let user = me()?;
        // The newest notifications of the communities the user was a member
        // of at the last answer are asked for WITH the list: when the list
        // is still those (nearly always), that is the whole read. A field
        // the service will not answer (the user has left that community) is
        // null and the list stands.
        let expected = STATE.with(|s| {
            let s = s.borrow();
            if s.mine.0 == user {
                s.mine.1.clone()
            } else {
                Vec::new()
            }
        });
        let mut asked = answers::paged(
            "myCommunities",
            &format!("user: {}", answers::quoted(&user)),
            &page,
            answers::MEMBERSHIP,
        );
        if !expected.is_empty() {
            asked.push_str(&format!(" {}", answers::newest_seqs(&user, &expected)));
        }
        let (mut data, block) = ask(asked, false).await?;
        if data.get("myCommunities").map_or(true, Value::is_null) {
            // The list itself was refused: asked alone, for the service's own words.
            let asked = answers::paged(
                "myCommunities",
                &format!("user: {}", answers::quoted(&user)),
                &page,
                answers::MEMBERSHIP,
            );
            data = ask(asked, true).await?.0;
        }
        let mut mine = answers::page(
            &data,
            "myCommunities",
            block,
            |row: answers::MembershipRow| api::Membership::from(row),
        )?;
        let now: Vec<u32> = joined(
            &mine
                .edges
                .iter()
                .map(|edge| edge.node.clone())
                .collect::<Vec<_>>(),
        );
        for edge in &mine.edges {
            remember(&edge.node.slug, edge.node.community);
        }
        if now.iter().any(|community| !expected.contains(community)) {
            // Not the communities that were expected: their notifications in a second query. If it cannot be answered they stay 0.
            data = ask(answers::newest_seqs(&user, &now), true)
                .await
                .map_or(Value::Null, |(data, _)| data);
        }
        // (Only of a first page: a later page's communities are not "the user's communities".)
        if page.after.is_none() && page.before.is_none() {
            STATE.with(|s| s.borrow_mut().mine = (user.clone(), now));
        }
        let mut rows: Vec<&mut api::Membership> =
            mine.edges.iter_mut().map(|edge| &mut edge.node).collect();
        with_unseen(&user, &data, &mut rows).await?;
        Ok(mine)
    }

    async fn community(&self, slug: String) -> Result<Option<api::CommunityView>> {
        own_view_only()?;
        let user = host::user();
        let by_slug = format!(
            "community(slug: {}) {{ {} }}",
            answers::quoted(&slug),
            answers::COMMUNITY
        );
        // What is asked about a community by its number: its staff, the
        // user's place in it, its categories and pinned topics, and (for
        // `unseen`) the user's newest notifications there. What the service
        // will not tell this asker is null and the rest stands: a place
        // (nobody is signed in to it), the content of a members-only
        // community and the notifications (the user is not a member).
        let about = |id: u32| {
            let mut asked = answers::paged(
                "staff",
                &format!("community: {id}"),
                &Page::first(STAFF_ROWS),
                answers::MEMBER,
            );
            asked.push_str(&format!(
                " categories(community: {id}) {{ {} }} pinned(community: {id}) {{ {} }}",
                answers::CATEGORY,
                answers::TOPIC
            ));
            if !user.is_empty() {
                asked.push_str(&format!(
                    " membership(community: {id}, user: {}) {{ {} }}",
                    answers::quoted(&user),
                    answers::MEMBERSHIP
                ));
                asked.push_str(&format!(" {}", answers::newest_seqs(&user, &[id])));
            }
            asked
        };

        // A community whose number an earlier answer gave (it was listed,
        // or opened before): ONE query. Otherwise the community by its
        // address first, and the rest with the number that gives: two.
        let known = STATE.with(|s| s.borrow().ids.get(&slug).copied());
        let mut read = None;
        if let Some(id) = known {
            if let Ok((data, block)) = ask(format!("{by_slug} {}", about(id)), false).await {
                match answers::field::<Option<answers::CommunityRow>>(&data, "community")?
                    .map(api::Community::from)
                {
                    Some(community) if community.id == id => read = Some((community, data, block)),
                    // The address is another community's now, or nobody's: read as one that is not known.
                    _ => {
                        STATE.with(|s| s.borrow_mut().ids.remove(&slug));
                    }
                }
            }
        }
        let (community, data, block) = match read {
            Some(read) => read,
            None => {
                let (data, _) = ask(by_slug, true).await?;
                let Some(row) =
                    answers::field::<Option<answers::CommunityRow>>(&data, "community")?
                else {
                    return Ok(None);
                };
                let community = api::Community::from(row);
                remember(&slug, community.id);
                let (data, block) = ask(about(community.id), false).await?;
                (community, data, block)
            }
        };
        let id = community.id;
        let open = !community.members_only;

        let staff = answers::page(&data, "staff", block, |row: answers::MemberRow| {
            api::Member::from(row)
        })?;
        let mut membership = answers::field::<Option<answers::MembershipRow>>(&data, "membership")
            .ok()
            .flatten()
            .map(api::Membership::from);
        let member = membership.as_ref().is_some_and(|m| is_member(m.standing));
        if member {
            if let Some(membership) = membership.as_mut() {
                membership.unseen =
                    answers::unseen(&answers::seqs(&data, id), seen_to(&user, id).await?);
            }
        }
        // The content was answered: the community is open, or the user is a member of it.
        let listed = data.get("categories").is_some_and(|field| !field.is_null())
            && data.get("pinned").is_some_and(|field| !field.is_null());
        let mut view = api::CommunityView {
            community,
            readable: listed,
            staff: staff.edges.into_iter().map(|edge| edge.node).collect(),
            ..Default::default()
        };
        if listed {
            view.categories = answers::field::<Vec<answers::CategoryRow>>(&data, "categories")?
                .into_iter()
                .map(Into::into)
                .collect();
            view.pinned = answers::field::<Vec<answers::TopicRow>>(&data, "pinned")?
                .into_iter()
                .map(Into::into)
                .collect();
            let mut pinned: Vec<&mut api::Topic> = view.pinned.iter_mut().collect();
            with_marks(&user, id, &mut pinned).await?;
        } else if open {
            // An open community's content is anybody's: the service's own words for why not.
            ask(format!("categories(community: {id}) {{ id }}"), true).await?;
        }
        view.membership = membership;
        Ok(Some(view))
    }

    async fn topics(
        &self,
        community: u32,
        category: u8,
        page: Page,
    ) -> Result<Connection<api::Topic>> {
        own_view_only()?;
        // Category 0: every category (the argument is left out).
        let fixed = match category {
            0 => format!("community: {community}"),
            category => format!("community: {community}, category: {category}"),
        };
        let (data, block) = ask(
            answers::paged("topics", &fixed, &page, answers::TOPIC),
            true,
        )
        .await?;
        let mut topics = answers::page(&data, "topics", block, |row: answers::TopicRow| {
            api::Topic::from(row)
        })?;
        let mut rows: Vec<&mut api::Topic> =
            topics.edges.iter_mut().map(|edge| &mut edge.node).collect();
        with_marks(&host::user(), community, &mut rows).await?;
        Ok(topics)
    }

    async fn topic(&self, community: u32, topic: u32) -> Result<Option<api::Topic>> {
        own_view_only()?;
        let (data, _) = ask(
            format!(
                "topic(community: {community}, id: {topic}) {{ {} }}",
                answers::TOPIC
            ),
            true,
        )
        .await?;
        let Some(mut found) =
            answers::field::<Option<answers::TopicRow>>(&data, "topic")?.map(api::Topic::from)
        else {
            return Ok(None);
        };
        with_marks(&host::user(), community, &mut [&mut found]).await?;
        Ok(Some(found))
    }

    async fn posts(&self, community: u32, topic: u32, page: Page) -> Result<Connection<api::Post>> {
        own_view_only()?;
        let asked = answers::paged(
            "posts",
            &format!("community: {community}, topic: {topic}"),
            &page,
            answers::POST,
        );
        let (data, block) = ask(asked, true).await?;
        // Each post's text is decompressed as it is read (`body::read`).
        answers::page(&data, "posts", block, |row: answers::PostRow| row.into())
    }

    async fn render(
        &self,
        texts: Vec<api::Written>,
        topic_link: String,
        authors: Vec<api::Wrote>,
    ) -> Result<Vec<String>> {
        own_view_only()?;
        let authors: Vec<(u16, String)> = authors
            .into_iter()
            .map(|wrote| (wrote.number, wrote.author))
            .collect();
        let topic = markdown::Topic {
            link: &topic_link,
            authors: &authors,
        };
        Ok(texts
            .iter()
            .map(|written| markdown::render(&written.text, &written.mentions, &topic))
            .collect())
    }

    async fn likes(
        &self,
        community: u32,
        topic: u32,
        post: u16,
        page: Page,
    ) -> Result<Connection<api::MemberRef>> {
        own_view_only()?;
        let asked = answers::paged(
            "likes",
            &format!("community: {community}, topic: {topic}, post: {post}"),
            &page,
            answers::MEMBER_REF,
        );
        let (data, block) = ask(asked, true).await?;
        answers::page(&data, "likes", block, |row: answers::RefRow| row.into())
    }

    async fn members(&self, community: u32, page: Page) -> Result<Connection<api::Member>> {
        own_view_only()?;
        let (data, block) = ask(
            answers::paged(
                "members",
                &format!("community: {community}"),
                &page,
                answers::MEMBER,
            ),
            true,
        )
        .await?;
        answers::page(&data, "members", block, |row: answers::MemberRow| {
            row.into()
        })
    }

    async fn member(&self, community: u32, account: String) -> Result<Option<api::Member>> {
        own_view_only()?;
        let name = self::account(&account)?.to_string();
        let (data, _) = ask(
            format!(
                "member(community: {community}, account: {}) {{ {} }}",
                answers::quoted(&name),
                answers::MEMBER
            ),
            true,
        )
        .await?;
        Ok(answers::field::<Option<answers::MemberRow>>(&data, "member")?.map(Into::into))
    }

    async fn member_posts(
        &self,
        community: u32,
        member: u32,
        page: Page,
    ) -> Result<Connection<api::PostRef>> {
        own_view_only()?;
        let asked = answers::paged(
            "memberPosts",
            &format!("community: {community}, member: {member}"),
            &page,
            answers::POST_REF,
        );
        let (data, block) = ask(asked, true).await?;
        answers::page(&data, "memberPosts", block, |row: answers::PostRefRow| {
            row.into()
        })
    }

    async fn notifications(
        &self,
        community: u32,
        page: Page,
    ) -> Result<Connection<api::Notification>> {
        let user = me()?;
        // Kept oldest first: asked for from the end, and turned over.
        let fixed = format!("community: {community}, user: {}", answers::quoted(&user));
        let asked = answers::paged(
            "notifications",
            &fixed,
            &answers::from_the_end(&page),
            answers::NOTIFICATION,
        );
        let (data, block) = ask(asked, true).await?;
        let seen = seen_to(&user, community).await?;
        Ok(answers::newest_first(answers::page(
            &data,
            "notifications",
            block,
            |row: answers::NotificationRow| row.seen_to(community, seen),
        )?))
    }

    async fn review_queue(&self, community: u32, page: Page) -> Result<Connection<api::Flag>> {
        me()?;
        let (data, block) = ask(
            answers::paged(
                "reviewQueue",
                &format!("community: {community}"),
                &page,
                answers::FLAG,
            ),
            true,
        )
        .await?;
        answers::page(&data, "reviewQueue", block, |row: answers::FlagRow| {
            row.into()
        })
    }

    async fn staff_log(&self, community: u32, page: Page) -> Result<Connection<api::LogEntry>> {
        me()?;
        // Kept oldest first: asked for from the end, and turned over.
        let asked = answers::paged(
            "staffLog",
            &format!("community: {community}"),
            &answers::from_the_end(&page),
            answers::LOG_ENTRY,
        );
        let (data, block) = ask(asked, true).await?;
        Ok(answers::newest_first(answers::page(
            &data,
            "staffLog",
            block,
            |row: answers::LogRow| api::LogEntry::from(row),
        )?))
    }

    async fn person(&self, account: String) -> Result<api::Person> {
        own_view_only()?;
        let name = self::account(&account)?.to_string();
        let only_the_account = api::Person {
            account: name.clone(),
            ..Default::default()
        };
        let now = pcp::now_ms();
        let (held, refused) = STATE.with(|s| {
            let s = s.borrow();
            let held = s
                .people
                .get(&name)
                .filter(|(_, read_at)| now.saturating_sub(*read_at) < PERSON_FRESH_MS)
                .map(|(person, _)| person.clone());
            (
                held,
                s.refused_at != 0 && now.saturating_sub(s.refused_at) < REFUSED_MS,
            )
        });
        if let Some(person) = held {
            return Ok(person);
        }
        // Profiles is not read without the user (nobody is signed in), and
        // is not asked again right after it said no.
        if refused || host::user().is_empty() {
            return Ok(only_the_account);
        }
        // Profiles owns this; its plugin decides whether Forum may read it
        // (and asks the user, once). Whatever it refuses with, the account
        // is shown by its name alone.
        let first = first_of_profiles().await;
        if !first {
            // What the first one learned: Profiles said no, to all of them.
            let refused = STATE.with(|s| {
                let at = s.borrow().refused_at;
                at != 0 && pcp::now_ms().saturating_sub(at) < REFUSED_MS
            });
            if refused {
                return Ok(only_the_account);
            }
        }
        let answer = profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE))
            .profile(name.clone())
            .await;
        if first {
            if answer.is_err() {
                STATE.with(|s| s.borrow_mut().refused_at = pcp::now_ms().max(1));
            }
            profiles_answered(answer.is_ok());
        }
        match answer {
            Ok(profile) => {
                let person = match profile {
                    // The picture's address is as Profiles gives it: a path
                    // of its own site (`/avatar/<account>`). The network's
                    // root host is not something a plugin is told, so the
                    // view puts `https://profiles.<root>` before it.
                    Some(profile) => api::Person {
                        account: name.clone(),
                        display_name: profile.display_name,
                        bio: profile.bio,
                        avatar: profile.avatar,
                    },
                    None => only_the_account,
                };
                STATE.with(|s| {
                    s.borrow_mut()
                        .people
                        .insert(name, (person.clone(), pcp::now_ms()))
                });
                Ok(person)
            }
            Err(_) => {
                STATE.with(|s| s.borrow_mut().refused_at = pcp::now_ms().max(1));
                Ok(only_the_account)
            }
        }
    }

    // ---- on the device ----

    async fn mark_read(&self, community: u32, topic: u32, post: u16) -> Result<()> {
        let user = me()?;
        let table = Table::<ReadMark>::new();
        // A mark only rises.
        if table
            .get(&(user.clone(), community, topic))
            .await?
            .is_some_and(|held| held.post >= post)
        {
            return Ok(());
        }
        table
            .put(&ReadMark {
                user,
                community,
                topic,
                post,
            })
            .await?;
        emit().local_changed(community);
        Ok(())
    }

    async fn mark_seen(&self, community: u32) -> Result<()> {
        let user = me()?;
        // Up to the newest the service has now.
        let (data, _) = ask(answers::newest_seqs(&user, &[community]), true).await?;
        let Some(newest) = answers::seqs(&data, community).into_iter().max() else {
            return Ok(());
        };
        if seen_to(&user, community).await? >= newest {
            return Ok(());
        }
        Table::<Seen>::new()
            .put(&Seen {
                user,
                community,
                seq: newest,
            })
            .await?;
        emit().local_changed(community);
        Ok(())
    }

    async fn save_draft(
        &self,
        community: u32,
        topic: u32,
        title: String,
        text: String,
    ) -> Result<()> {
        let user = me()?;
        if text.is_empty() {
            Table::<Draft>::new()
                .erase(&(user, community, topic))
                .await?;
        } else {
            Table::<Draft>::new()
                .put(&Draft {
                    user,
                    community,
                    topic,
                    title,
                    text,
                    saved: now_seconds(),
                })
                .await?;
        }
        emit().local_changed(community);
        Ok(())
    }

    async fn draft(&self, community: u32, topic: u32) -> Result<(String, String)> {
        let user = me()?;
        Ok(Table::<Draft>::new()
            .get(&(user, community, topic))
            .await?
            .map(|draft| (draft.title, draft.text))
            .unwrap_or_default())
    }

    // ---- commands ----

    async fn create_community(
        &self,
        slug: String,
        meta: api::Meta,
        members_only: bool,
        invite_only: bool,
        members_invite: bool,
    ) -> Result<String> {
        me()?;
        // `createCommunity(slug, flags, hue, glyph, name, description)`
        let flags = policy_flags(members_only, invite_only, members_invite);
        let id = act(
            "createCommunity",
            psio::to_pssz(&(
                slug,
                flags,
                meta.hue,
                meta.glyph,
                meta.name,
                meta.description,
            )),
        )
        .await?;
        // The new community's number is the chain's to give and is not in
        // the transaction's id: 0 says "one of the user's communities".
        emit().membership_changed(0);
        Ok(id)
    }

    async fn set_policy(
        &self,
        community: u32,
        members_only: bool,
        invite_only: bool,
        members_invite: bool,
    ) -> Result<String> {
        me()?;
        // `setPolicy(community, flags)`
        let id = act(
            "setPolicy",
            psio::to_pssz(&(
                community,
                policy_flags(members_only, invite_only, members_invite),
            )),
        )
        .await?;
        emit().settings_changed(community);
        Ok(id)
    }

    async fn set_meta(&self, community: u32, meta: api::Meta) -> Result<String> {
        me()?;
        // `setMeta(community, hue, glyph, name, description)`
        let id = act(
            "setMeta",
            psio::to_pssz(&(community, meta.hue, meta.glyph, meta.name, meta.description)),
        )
        .await?;
        emit().settings_changed(community);
        Ok(id)
    }

    async fn set_category(
        &self,
        community: u32,
        category: u8,
        name: String,
        description: String,
        hue: u16,
        staff_only: bool,
    ) -> Result<String> {
        me()?;
        // `setCategory(community, category, hue, flags, name, description)`
        let flags = if staff_only {
            category_flag::STAFF_ONLY
        } else {
            0
        };
        let id = act(
            "setCategory",
            psio::to_pssz(&(community, category, hue, flags, name, description)),
        )
        .await?;
        emit().settings_changed(community);
        Ok(id)
    }

    async fn remove_category(&self, community: u32, category: u8) -> Result<String> {
        me()?;
        let id = act("removeCategory", psio::to_pssz(&(community, category))).await?;
        emit().settings_changed(community);
        Ok(id)
    }

    async fn transfer_ownership(&self, community: u32, to: String) -> Result<String> {
        me()?;
        let id = act(
            "transferOwnership",
            psio::to_pssz(&(community, account(&to)?)),
        )
        .await?;
        emit().settings_changed(community);
        emit().membership_changed(community);
        Ok(id)
    }

    async fn join(&self, community: u32) -> Result<String> {
        me()?;
        let id = act("join", psio::to_pssz(&(community,))).await?;
        emit().membership_changed(community);
        emit().changed(community, 0);
        Ok(id)
    }

    async fn leave(&self, community: u32) -> Result<String> {
        me()?;
        let id = act("leave", psio::to_pssz(&(community,))).await?;
        emit().membership_changed(community);
        emit().changed(community, 0);
        Ok(id)
    }

    async fn invite(&self, community: u32, account: String) -> Result<String> {
        me()?;
        act(
            "invite",
            psio::to_pssz(&(community, self::account(&account)?)),
        )
        .await
    }

    async fn accept_invite(&self, community: u32) -> Result<String> {
        me()?;
        let id = act("acceptInvite", psio::to_pssz(&(community,))).await?;
        emit().membership_changed(community);
        emit().changed(community, 0);
        Ok(id)
    }

    async fn decline_invite(&self, community: u32) -> Result<String> {
        me()?;
        let id = act("declineInvite", psio::to_pssz(&(community,))).await?;
        emit().membership_changed(community);
        Ok(id)
    }

    async fn create_invite_link(&self, community: u32, uses: u16, days: u16) -> Result<String> {
        me()?;
        // The secret is made here and is in the link only; the chain is
        // told the first 16 bytes of its SHA-256.
        // `createInviteLink(community, secretHash, uses, expires)`
        let secret = random_secret()?;
        let expires = body::days_from(now_seconds(), days);
        act(
            "createInviteLink",
            psio::to_pssz(&(community, body::secret_hash(&secret), uses, expires)),
        )
        .await?;
        Ok(body::secret_hex(&secret))
    }

    async fn join_with_link(&self, community: u32, secret: String) -> Result<String> {
        me()?;
        let secret = body::secret_of(&secret).map_err(Error::new)?;
        // `joinWithLink(community, secret)`
        let id = act("joinWithLink", psio::to_pssz(&(community, secret))).await?;
        emit().membership_changed(community);
        emit().changed(community, 0);
        Ok(id)
    }

    async fn set_role(&self, community: u32, account: String, role: u8) -> Result<String> {
        me()?;
        let id = act(
            "setRole",
            psio::to_pssz(&(community, self::account(&account)?, role)),
        )
        .await?;
        emit().changed(community, 0);
        Ok(id)
    }

    async fn silence(&self, community: u32, account: String, days: u16) -> Result<String> {
        me()?;
        // `silence(community, account, until)`: 0 ends a silence.
        let until = match days {
            0 => 0,
            days => body::days_from(now_seconds(), days),
        };
        let id = act(
            "silence",
            psio::to_pssz(&(community, self::account(&account)?, until)),
        )
        .await?;
        emit().changed(community, 0);
        Ok(id)
    }

    async fn ban(&self, community: u32, account: String) -> Result<String> {
        me()?;
        let id = act("ban", psio::to_pssz(&(community, self::account(&account)?))).await?;
        emit().changed(community, 0);
        Ok(id)
    }

    async fn unban(&self, community: u32, account: String) -> Result<String> {
        me()?;
        let id = act(
            "unban",
            psio::to_pssz(&(community, self::account(&account)?)),
        )
        .await?;
        emit().changed(community, 0);
        Ok(id)
    }

    async fn new_topic(
        &self,
        community: u32,
        category: u8,
        title: String,
        text: String,
    ) -> Result<String> {
        let user = me()?;
        let body = stored(&text)?;
        // `newTopic(community, category, title, brotli, textLen, body)`
        let id = act(
            "newTopic",
            psio::to_pssz(&(
                community,
                category,
                title,
                body.brotli,
                body.text_len,
                body.bytes,
            )),
        )
        .await?;
        drop_draft(&user, community, 0).await;
        emit().changed(community, 0);
        Ok(id)
    }

    async fn reply(
        &self,
        community: u32,
        topic: u32,
        reply_to: u16,
        mentions: Vec<String>,
        text: String,
    ) -> Result<String> {
        let user = me()?;
        if mentions.len() > forum_core::rows::bound::MENTIONS {
            return Err(Error::new("a post mentions at most 8 accounts"));
        }
        let mentions = mentions
            .iter()
            .map(|name| account(name))
            .collect::<Result<Vec<AccountNumber>>>()?;
        let body = stored(&text)?;
        // `reply(community, topic, replyTo, mentions, brotli, textLen, body)`
        let id = act(
            "reply",
            psio::to_pssz(&(
                community,
                topic,
                reply_to,
                mentions,
                body.brotli,
                body.text_len,
                body.bytes,
            )),
        )
        .await?;
        drop_draft(&user, community, topic).await;
        emit().changed(community, topic);
        Ok(id)
    }

    async fn edit_post(
        &self,
        community: u32,
        topic: u32,
        post: u16,
        text: String,
    ) -> Result<String> {
        me()?;
        let body = stored(&text)?;
        // `editPost(community, topic, post, brotli, textLen, body)`
        let id = act(
            "editPost",
            psio::to_pssz(&(
                community,
                topic,
                post,
                body.brotli,
                body.text_len,
                body.bytes,
            )),
        )
        .await?;
        emit().changed(community, topic);
        Ok(id)
    }

    async fn edit_topic(
        &self,
        community: u32,
        topic: u32,
        title: String,
        category: u8,
    ) -> Result<String> {
        me()?;
        let id = act(
            "editTopic",
            psio::to_pssz(&(community, topic, title, category)),
        )
        .await?;
        emit().changed(community, topic);
        Ok(id)
    }

    async fn delete_post(&self, community: u32, topic: u32, post: u16) -> Result<String> {
        me()?;
        let id = act("deletePost", psio::to_pssz(&(community, topic, post))).await?;
        emit().changed(community, topic);
        Ok(id)
    }

    async fn like(&self, community: u32, topic: u32, post: u16, on: bool) -> Result<String> {
        me()?;
        let id = act("like", psio::to_pssz(&(community, topic, post, on))).await?;
        emit().changed(community, topic);
        Ok(id)
    }

    async fn flag(&self, community: u32, topic: u32, post: u16, reason: u8) -> Result<String> {
        me()?;
        let id = act("flag", psio::to_pssz(&(community, topic, post, reason))).await?;
        emit().changed(community, topic);
        Ok(id)
    }

    async fn set_topic_flags(
        &self,
        community: u32,
        topic: u32,
        pinned: bool,
        closed: bool,
        unlisted: bool,
    ) -> Result<String> {
        me()?;
        // `setTopicFlags(community, topic, flags)`
        let flags = (if pinned { topic_flag::PINNED } else { 0 })
            | (if closed { topic_flag::CLOSED } else { 0 })
            | (if unlisted { topic_flag::UNLISTED } else { 0 });
        let id = act("setTopicFlags", psio::to_pssz(&(community, topic, flags))).await?;
        emit().changed(community, topic);
        Ok(id)
    }

    async fn hide_post(
        &self,
        community: u32,
        topic: u32,
        post: u16,
        hidden: bool,
    ) -> Result<String> {
        me()?;
        let id = act("hidePost", psio::to_pssz(&(community, topic, post, hidden))).await?;
        emit().changed(community, topic);
        Ok(id)
    }

    async fn resolve_flags(&self, community: u32, topic: u32, post: u16) -> Result<String> {
        me()?;
        let id = act("resolveFlags", psio::to_pssz(&(community, topic, post))).await?;
        emit().changed(community, topic);
        Ok(id)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [ReadMark, Seen, Draft],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Forum, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flags_of_a_policy() {
        assert_eq!(policy_flags(false, false, false), 0);
        assert_eq!(
            policy_flags(true, false, true),
            policy::MEMBERS_ONLY | policy::MEMBERS_INVITE
        );
        assert_eq!(policy_flags(true, true, true), policy::ALL);
    }

    #[test]
    fn an_action_is_packed_as_the_service_reads_it() {
        // `reply(community, topic, replyTo, mentions, brotli, textLen, body)`
        // as the service's own argument record packs it.
        let mentions = vec![account("alice").unwrap(), account("bob").unwrap()];
        let body = body::pack("hello").unwrap();
        let ours = psio::to_pssz(&(
            7u32,
            9u32,
            2u16,
            mentions.clone(),
            body.brotli,
            body.text_len,
            body.bytes.clone(),
        ));
        let back: (u32, u32, u16, Vec<AccountNumber>, bool, u16, Vec<u8>) =
            psio::from_pssz(&ours).unwrap();
        assert_eq!(back, (7, 9, 2, mentions, false, 5, b"hello".to_vec()));
        assert!(account("Not An Account").is_err());
    }

    /// What a client asks a module first: the interfaces (with `draft`'s
    /// pair) and the tables can be written as a schema.
    #[test]
    fn the_schema_can_be_written() {
        assert!(!__schema().is_empty());
    }

    #[test]
    fn an_event_that_is_not_the_services_says_nothing() {
        assert_eq!(told(&[], 1), None);
        assert_eq!(told(&[1, 2, 3], 1), None);
    }
}
