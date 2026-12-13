//! The one module of query text and answer parsing: what is asked of
//! `forum`'s query service, and what its answers are in the interface's
//! types. Nothing else in the plugin, and nothing in a view, knows what an
//! answer looks like. It needs no host.
//!
//! Every list is the service's connection, passed through: its cursors and
//! its page info are the service's own, never made here. The two lists the
//! service keeps oldest first and a view shows newest first (notifications,
//! the staff log) are asked for from their end and turned over ([`newest_first`]).

use crate::api;
use crate::body;
use psibase_client_plugin::{Connection, Edge, Error, Page, PageInfo, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;

/// A string as GraphQL text takes it.
pub fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

/// The page as a field's arguments, each preceded by a comma: exactly what
/// the caller gave. With none given the service answers its first page.
pub fn page_args(page: &Page) -> String {
    let mut out = String::new();
    if let Some(first) = page.first {
        out.push_str(&format!(", first: {}", first.min(i32::MAX as u32)));
    }
    if let Some(after) = &page.after {
        out.push_str(&format!(", after: {}", quoted(after)));
    }
    if let Some(last) = page.last {
        out.push_str(&format!(", last: {}", last.min(i32::MAX as u32)));
    }
    if let Some(before) = &page.before {
        out.push_str(&format!(", before: {}", quoted(before)));
    }
    out
}

/// The rows of a page when a list that is turned over is asked for with no size.
pub const DEFAULT_ROWS: u32 = 25;

/// The page to ask the service for, of a list it keeps OLDEST first, when
/// the caller pages it NEWEST first: the caller's `first`/`after` (the
/// newest, then older) are the service's `last`/`before`, and the other
/// way round. The answer is then turned over with [`newest_first`].
pub fn from_the_end(page: &Page) -> Page {
    let mut asked = Page {
        first: page.last,
        after: page.before.clone(),
        last: page.first,
        before: page.after.clone(),
    };
    if asked.first.is_none() && asked.last.is_none() {
        asked.last = Some(DEFAULT_ROWS);
    }
    asked
}

/// A page read with [`from_the_end`], in the caller's order: the rows
/// reversed, each with the cursor the service gave it; "next" is older
/// (the service's "previous"), and the page's start is the service's end.
pub fn newest_first<T>(mut page: Connection<T>) -> Connection<T> {
    page.edges.reverse();
    let info = page.page_info;
    page.page_info = PageInfo {
        has_next_page: info.has_previous_page,
        has_previous_page: info.has_next_page,
        start_cursor: info.end_cursor,
        end_cursor: info.start_cursor,
    };
    page
}

const REF: &str = "no account";

pub const COMMUNITY: &str = "id slug name glyph hue description created owner membersOnly inviteOnly membersInvite members topics posts lastActivity";
pub const CATEGORY: &str = "id name description hue staffOnly topics";
pub const MEMBERSHIP: &str = "community slug name glyph hue memberNo role standing until owner";
pub const TOPIC: &str =
    "id category title pinned closed unlisted author { no account } created bumped replies likes lastPoster { no account } posters { no account }";
pub const POST: &str = "number author { no account } time replyTo edited deleted hidden brotli textLen body mentions { no account } likes liked";
pub const MEMBER: &str = "no account role topics posts likesReceived lastPost";
pub const POST_REF: &str = "topic post time title";
pub const NOTIFICATION: &str = "seq kind actor { no account } topic post time title";
pub const FLAG: &str = "topic post reporter { no account } reason time title";
pub const LOG_ENTRY: &str = "seq kind actor { no account } target { no account } topic post time";
pub const MEMBER_REF: &str = REF;

/// What is selected of a connection whose rows are `row`.
pub fn connection(row: &str) -> String {
    format!("{{ edges {{ cursor node {{ {row} }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }}")
}

/// A connection field as query text: `name(<fixed>, <page>) { ... }`.
/// `fixed`: the field's other arguments (`community: 3`), or empty.
pub fn paged(name: &str, fixed: &str, page: &Page, row: &str) -> String {
    let args = format!("{fixed}{}", page_args(page));
    let args = args.trim_start_matches(", ");
    if args.is_empty() {
        format!("{name} {}", connection(row))
    } else {
        format!("{name}({args}) {}", connection(row))
    }
}

/// The newest notifications' numbers in each of `communities`, one field
/// each (`n<community>`): what `unseen` is counted from. The service
/// keeps at most 32 for a member.
pub fn newest_seqs(user: &str, communities: &[u32]) -> String {
    communities
        .iter()
        .map(|community| format!("n{community}: notifications(community: {community}, user: {}, last: 32) {{ edges {{ node {{ seq }} }} }}", quoted(user)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The numbers a field of [`newest_seqs`] answered; none if it is not there.
pub fn seqs(data: &Value, community: u32) -> Vec<u32> {
    #[derive(Deserialize)]
    struct Node {
        seq: u32,
    }
    #[derive(Deserialize)]
    struct Row {
        node: Node,
    }
    #[derive(Deserialize)]
    struct Rows {
        edges: Vec<Row>,
    }
    field::<Option<Rows>>(data, &format!("n{community}"))
        .ok()
        .flatten()
        .map(|rows| rows.edges.into_iter().map(|row| row.node.seq).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------
// The answers

/// The data of a GraphQL answer (`{"data":…,"errors":[{"message":…}]}`).
/// `whole`: a field the service could not answer is the failure of the
/// query, in the service's words; otherwise it is null in the data and the
/// rest stands, and only an answer with no data at all is a failure (a
/// query the service refused or does not have).
pub fn data(answer: &[u8], whole: bool) -> Result<Value> {
    let mut answer: Value = serde_json::from_slice(answer)
        .map_err(|e| Error::new(format!("the forum service's answer: {e}")))?;
    let refusal = answer
        .get("errors")
        .and_then(Value::as_array)
        .and_then(|errors| errors.first())
        .map(|error| {
            error
                .get("message")
                .and_then(Value::as_str)
                .map_or_else(|| error.to_string(), str::to_string)
        });
    let data = answer.get_mut("data").map_or(Value::Null, Value::take);
    match refusal {
        Some(message) if whole || data.is_null() => Err(Error::new(message)),
        None if data.is_null() => Err(Error::new("the service gave no answer")),
        _ => Ok(data),
    }
}

/// One field of the data, as `T`.
pub fn field<T: DeserializeOwned>(data: &Value, name: &str) -> Result<T> {
    let value = data.get(name).cloned().unwrap_or(Value::Null);
    serde_json::from_value(value)
        .map_err(|e| Error::new(format!("the forum service's answer, {name}: {e}")))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InfoRow {
    has_next_page: bool,
    has_previous_page: bool,
    start_cursor: Option<String>,
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
struct EdgeRow<T> {
    cursor: String,
    node: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectionRow<T> {
    edges: Vec<EdgeRow<T>>,
    page_info: InfoRow,
}

/// One connection of the data: the service's rows, cursors and page info
/// as they are, read at `block`.
pub fn page<R: DeserializeOwned, T>(
    data: &Value,
    name: &str,
    block: u32,
    mut row: impl FnMut(R) -> T,
) -> Result<Connection<T>> {
    let read: ConnectionRow<R> = field(data, name)?;
    Ok(Connection {
        edges: read
            .edges
            .into_iter()
            .map(|edge| Edge {
                node: row(edge.node),
                cursor: edge.cursor,
            })
            .collect(),
        page_info: PageInfo {
            has_next_page: read.page_info.has_next_page,
            has_previous_page: read.page_info.has_previous_page,
            start_cursor: read.page_info.start_cursor.unwrap_or_default(),
            end_cursor: read.page_info.end_cursor.unwrap_or_default(),
        },
        block,
    })
}

// ---------------------------------------------------------------------
// The rows, as the service names their fields

#[derive(Deserialize, Default)]
pub struct RefRow {
    no: u32,
    account: String,
}

impl From<RefRow> for api::MemberRef {
    fn from(row: RefRow) -> Self {
        api::MemberRef {
            no: row.no,
            account: row.account,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityRow {
    id: u32,
    slug: String,
    name: String,
    glyph: String,
    hue: u16,
    description: String,
    created: u32,
    owner: String,
    members_only: bool,
    invite_only: bool,
    members_invite: bool,
    members: u32,
    topics: u32,
    posts: u32,
    last_activity: u32,
}

impl From<CommunityRow> for api::Community {
    fn from(row: CommunityRow) -> Self {
        api::Community {
            id: row.id,
            slug: row.slug,
            name: row.name,
            glyph: row.glyph,
            hue: row.hue,
            description: row.description,
            created: row.created,
            owner: row.owner,
            members_only: row.members_only,
            invite_only: row.invite_only,
            members_invite: row.members_invite,
            members: row.members,
            topics: row.topics,
            posts: row.posts,
            last_activity: row.last_activity,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRow {
    id: u8,
    name: String,
    description: String,
    hue: u16,
    staff_only: bool,
    topics: u32,
}

impl From<CategoryRow> for api::Category {
    fn from(row: CategoryRow) -> Self {
        api::Category {
            id: row.id,
            name: row.name,
            description: row.description,
            hue: row.hue,
            staff_only: row.staff_only,
            topics: row.topics,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MembershipRow {
    community: u32,
    slug: String,
    name: String,
    glyph: String,
    hue: u16,
    member_no: u32,
    role: u8,
    standing: u8,
    until: u32,
    owner: bool,
}

/// `unseen` is the device's to say: 0 here.
impl From<MembershipRow> for api::Membership {
    fn from(row: MembershipRow) -> Self {
        api::Membership {
            community: row.community,
            slug: row.slug,
            name: row.name,
            glyph: row.glyph,
            hue: row.hue,
            member_no: row.member_no,
            role: row.role,
            standing: row.standing,
            until: row.until,
            owner: row.owner,
            unseen: 0,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicRow {
    id: u32,
    category: u8,
    title: String,
    pinned: bool,
    closed: bool,
    unlisted: bool,
    author: RefRow,
    created: u32,
    bumped: u32,
    replies: u16,
    likes: u32,
    last_poster: RefRow,
    posters: Vec<RefRow>,
}

/// `read` is the device's to say: 0 here.
impl From<TopicRow> for api::Topic {
    fn from(row: TopicRow) -> Self {
        api::Topic {
            id: row.id,
            category: row.category,
            title: row.title,
            pinned: row.pinned,
            closed: row.closed,
            unlisted: row.unlisted,
            author: row.author.into(),
            created: row.created,
            bumped: row.bumped,
            replies: row.replies,
            likes: row.likes,
            last_poster: row.last_poster.into(),
            posters: row.posters.into_iter().map(Into::into).collect(),
            read: 0,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostRow {
    number: u16,
    author: RefRow,
    time: u32,
    reply_to: u16,
    edited: u32,
    deleted: bool,
    hidden: bool,
    brotli: bool,
    text_len: u16,
    body: String,
    mentions: Vec<RefRow>,
    likes: u32,
    liked: bool,
}

/// The post with its text: decompressed here, to at most its stated length.
impl From<PostRow> for api::Post {
    fn from(row: PostRow) -> Self {
        let (text, unreadable, stored_len) = body::read(
            row.brotli,
            row.text_len,
            &row.body,
            row.deleted || row.hidden,
        );
        api::Post {
            number: row.number,
            author: row.author.into(),
            time: row.time,
            reply_to: row.reply_to,
            edited: row.edited,
            deleted: row.deleted,
            hidden: row.hidden,
            text,
            unreadable,
            mentions: row.mentions.into_iter().map(Into::into).collect(),
            likes: row.likes,
            liked: row.liked,
            text_len: row.text_len,
            stored_len,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberRow {
    no: u32,
    account: String,
    role: u8,
    topics: u32,
    posts: u32,
    likes_received: u32,
    last_post: u32,
}

impl From<MemberRow> for api::Member {
    fn from(row: MemberRow) -> Self {
        api::Member {
            no: row.no,
            account: row.account,
            role: row.role,
            topics: row.topics,
            posts: row.posts,
            likes_received: row.likes_received,
            last_post: row.last_post,
        }
    }
}

#[derive(Deserialize)]
pub struct PostRefRow {
    topic: u32,
    post: u16,
    time: u32,
    title: String,
}

impl From<PostRefRow> for api::PostRef {
    fn from(row: PostRefRow) -> Self {
        api::PostRef {
            topic: row.topic,
            post: row.post,
            time: row.time,
            title: row.title,
        }
    }
}

#[derive(Deserialize)]
pub struct NotificationRow {
    seq: u32,
    kind: u8,
    actor: RefRow,
    topic: u32,
    post: u16,
    time: u32,
    title: String,
}

impl NotificationRow {
    /// In `community`, for a device that has seen its notifications up to `seen`.
    pub fn seen_to(self, community: u32, seen: u32) -> api::Notification {
        api::Notification {
            community,
            seq: self.seq,
            kind: self.kind,
            actor: self.actor.into(),
            topic: self.topic,
            post: self.post,
            time: self.time,
            title: self.title,
            seen: self.seq <= seen,
        }
    }
}

#[derive(Deserialize)]
pub struct FlagRow {
    topic: u32,
    post: u16,
    reporter: RefRow,
    reason: u8,
    time: u32,
    title: String,
}

impl From<FlagRow> for api::Flag {
    fn from(row: FlagRow) -> Self {
        api::Flag {
            topic: row.topic,
            post: row.post,
            reporter: row.reporter.into(),
            reason: row.reason,
            time: row.time,
            title: row.title,
        }
    }
}

#[derive(Deserialize)]
pub struct LogRow {
    seq: u32,
    kind: u8,
    actor: RefRow,
    target: RefRow,
    topic: u32,
    post: u16,
    time: u32,
}

impl From<LogRow> for api::LogEntry {
    fn from(row: LogRow) -> Self {
        api::LogEntry {
            seq: row.seq,
            kind: row.kind,
            actor: row.actor.into(),
            target: row.target.into(),
            topic: row.topic,
            post: row.post,
            time: row.time,
        }
    }
}

/// How many of these notification numbers are after `seen`.
pub fn unseen(seqs: &[u32], seen: u32) -> u32 {
    seqs.iter().filter(|seq| **seq > seen).count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(answer: &str, whole: bool) -> Result<Value> {
        super::data(answer.as_bytes(), whole)
    }

    #[test]
    fn a_refusal_is_the_failure_of_a_whole_query_and_null_in_a_partial_one() {
        let partly = r#"{"data":{"membership":null,"pulse":3},"errors":[{"message":"this community is private","path":["membership"]}]}"#;
        assert_eq!(
            data(partly, true).unwrap_err().to_string(),
            "this community is private"
        );
        assert_eq!(data(partly, false).unwrap()["pulse"], 3);
        // No data at all: a failure either way, in the service's words.
        for whole in [true, false] {
            assert_eq!(
                data(r#"{"errors":[{"message":"no such field"}]}"#, whole)
                    .unwrap_err()
                    .to_string(),
                "no such field"
            );
            assert_eq!(
                data(r#"{"data":null,"errors":[{"message":"refused"}]}"#, whole)
                    .unwrap_err()
                    .to_string(),
                "refused"
            );
            assert!(data("not json", whole).is_err());
        }
        assert_eq!(data(r#"{"data":{"pulse":3}}"#, true).unwrap()["pulse"], 3);
    }

    #[test]
    fn a_page_is_asked_for_as_it_was_given() {
        assert_eq!(page_args(&Page::first(20)), ", first: 20");
        assert_eq!(
            page_args(&Page::after(20, "00ff")),
            ", first: 20, after: \"00ff\""
        );
        assert_eq!(
            page_args(&Page::before(5, "a\"b")),
            ", last: 5, before: \"a\\\"b\""
        );
        assert_eq!(page_args(&Page::default()), "");
    }

    #[test]
    fn a_connection_field_as_text() {
        assert_eq!(
            paged("communities", "", &Page::first(2), "id"),
            format!("communities(first: 2) {}", connection("id"))
        );
        assert_eq!(
            paged("communities", "", &Page::default(), "id"),
            format!("communities {}", connection("id"))
        );
        assert_eq!(
            paged("topics", "community: 3", &Page::after(2, "0a"), "id"),
            format!(
                "topics(community: 3, first: 2, after: \"0a\") {}",
                connection("id")
            )
        );
        assert_eq!(
            paged("topics", "community: 3", &Page::default(), "id"),
            format!("topics(community: 3) {}", connection("id"))
        );
    }

    #[test]
    fn the_newest_numbers_of_several_communities() {
        let asked = newest_seqs("alice", &[3, 9]);
        assert!(
            asked.starts_with("n3: notifications(community: 3, user: \"alice\", last: 32)"),
            "{asked}"
        );
        assert!(
            asked.contains(" n9: notifications(community: 9,"),
            "{asked}"
        );
        let data = data(r#"{"data":{"n3":{"edges":[{"node":{"seq":4}},{"node":{"seq":5}}]},"n9":{"edges":[]}}}"#, true).unwrap();
        assert_eq!(seqs(&data, 3), [4, 5]);
        assert_eq!(seqs(&data, 9), Vec::<u32>::new());
        assert_eq!(seqs(&data, 12), Vec::<u32>::new());
    }

    #[test]
    fn a_list_kept_oldest_first_is_asked_for_from_its_end() {
        assert_eq!(from_the_end(&Page::first(10)), Page::last(10));
        assert_eq!(from_the_end(&Page::after(10, "07")), Page::before(10, "07"));
        assert_eq!(from_the_end(&Page::before(10, "09")), Page::after(10, "09"));
        assert_eq!(from_the_end(&Page::default()), Page::last(DEFAULT_ROWS));
    }

    const NOTIFICATIONS: &str = r#"{"data":{"notifications":{
        "edges":[
            {"cursor":"00000005","node":{"seq":5,"kind":1,"actor":{"no":2,"account":"bob"},"topic":7,"post":3,"time":100,"title":"Hello"}},
            {"cursor":"00000006","node":{"seq":6,"kind":3,"actor":{"no":0,"account":""},"topic":7,"post":1,"time":110,"title":"Hello"}},
            {"cursor":"00000007","node":{"seq":7,"kind":2,"actor":{"no":4,"account":"carol"},"topic":9,"post":2,"time":120,"title":"Other"}}
        ],
        "pageInfo":{"hasNextPage":false,"hasPreviousPage":true,"startCursor":"00000005","endCursor":"00000007"}
    }}}"#;

    #[test]
    fn a_connection_keeps_the_services_cursors_and_page_info() {
        let data = data(NOTIFICATIONS, true).unwrap();
        let page = page(&data, "notifications", 42, |row: NotificationRow| {
            row.seen_to(3, 6)
        })
        .unwrap();
        assert_eq!(page.block, 42);
        assert_eq!(
            page.edges
                .iter()
                .map(|e| (e.cursor.as_str(), e.node.seq, e.node.seen))
                .collect::<Vec<_>>(),
            [
                ("00000005", 5, true),
                ("00000006", 6, true),
                ("00000007", 7, false)
            ]
        );
        assert_eq!(
            page.edges[0].node,
            api::Notification {
                community: 3,
                seq: 5,
                kind: 1,
                actor: api::MemberRef {
                    no: 2,
                    account: "bob".into()
                },
                topic: 7,
                post: 3,
                time: 100,
                title: "Hello".into(),
                seen: true,
            }
        );
        assert_eq!(
            page.page_info,
            PageInfo {
                has_next_page: false,
                has_previous_page: true,
                start_cursor: "00000005".into(),
                end_cursor: "00000007".into()
            }
        );
    }

    #[test]
    fn newest_first_turns_the_page_over() {
        let data = data(NOTIFICATIONS, true).unwrap();
        let page = newest_first(
            page(&data, "notifications", 42, |row: NotificationRow| {
                row.seen_to(3, 0)
            })
            .unwrap(),
        );
        // The rows are reversed and each keeps its own cursor.
        assert_eq!(
            page.edges
                .iter()
                .map(|e| (e.cursor.as_str(), e.node.seq))
                .collect::<Vec<_>>(),
            [("00000007", 7), ("00000006", 6), ("00000005", 5)]
        );
        // "Next" is older: the service said there are rows before these.
        assert_eq!(
            page.page_info,
            PageInfo {
                has_next_page: true,
                has_previous_page: false,
                start_cursor: "00000007".into(),
                end_cursor: "00000005".into()
            }
        );
        // The page of older rows is asked for with the cursor the service gave the oldest.
        let older = from_the_end(&Page::after(3, page.page_info.end_cursor.clone()));
        assert_eq!(page_args(&older), ", last: 3, before: \"00000005\"");
        assert_eq!(page.block, 42);
    }

    #[test]
    fn an_empty_page_has_empty_cursors() {
        let answer = r#"{"data":{"topics":{"edges":[],"pageInfo":{"hasNextPage":false,"hasPreviousPage":false,"startCursor":null,"endCursor":null}}}}"#;
        let page = page(
            &data(answer, true).unwrap(),
            "topics",
            0,
            |row: TopicRow| api::Topic::from(row),
        )
        .unwrap();
        assert_eq!(page, Connection::default());
    }

    #[test]
    fn a_topic_and_a_post_are_read() {
        let stored = body::pack(&"The same words, again and again. ".repeat(30)).unwrap();
        assert!(stored.brotli);
        let answer = format!(
            r#"{{"data":{{
                "topic":{{"id":7,"category":2,"title":"Hello","pinned":true,"closed":false,"unlisted":false,"author":{{"no":1,"account":"alice"}},
                    "created":10,"bumped":20,"replies":4,"likes":9,"lastPoster":{{"no":2,"account":"bob"}},"posters":[{{"no":1,"account":"alice"}},{{"no":2,"account":"bob"}}]}},
                "posts":{{"edges":[
                    {{"cursor":"0001","node":{{"number":1,"author":{{"no":1,"account":"alice"}},"time":10,"replyTo":0,"edited":0,"deleted":false,"hidden":false,
                        "brotli":true,"textLen":{len},"body":"{hex}","mentions":[{{"no":2,"account":"bob"}}],"likes":3,"liked":true}}}},
                    {{"cursor":"0002","node":{{"number":2,"author":{{"no":2,"account":"bob"}},"time":11,"replyTo":1,"edited":12,"deleted":false,"hidden":false,
                        "brotli":true,"textLen":{short},"body":"{hex}","mentions":[],"likes":0,"liked":false}}}},
                    {{"cursor":"0003","node":{{"number":3,"author":{{"no":2,"account":"bob"}},"time":13,"replyTo":0,"edited":0,"deleted":true,"hidden":false,
                        "brotli":false,"textLen":0,"body":"","mentions":[],"likes":0,"liked":false}}}}
                ],"pageInfo":{{"hasNextPage":true,"hasPreviousPage":false,"startCursor":"0001","endCursor":"0003"}}}}
            }}}}"#,
            len = stored.text_len,
            short = stored.text_len - 1,
            hex = psio::hex::to_hex_lower(&stored.bytes),
        );
        let data = data(&answer, true).unwrap();
        let topic: Option<TopicRow> = field(&data, "topic").unwrap();
        let topic = api::Topic::from(topic.unwrap());
        assert_eq!(
            (
                topic.id,
                topic.category,
                topic.pinned,
                topic.replies,
                topic.read
            ),
            (7, 2, true, 4, 0)
        );
        assert_eq!(
            topic.last_poster,
            api::MemberRef {
                no: 2,
                account: "bob".into()
            }
        );
        assert_eq!(topic.posters.len(), 2);

        let posts = page(&data, "posts", 0, |row: PostRow| api::Post::from(row)).unwrap();
        assert_eq!(posts.page_info.end_cursor, "0003");
        let first = &posts.edges[0].node;
        assert_eq!(first.text, "The same words, again and again. ".repeat(30));
        assert_eq!(
            (
                first.unreadable,
                first.text_len,
                first.stored_len as usize,
                first.liked
            ),
            (false, stored.text_len, stored.bytes.len(), true)
        );
        assert_eq!(
            first.mentions,
            [api::MemberRef {
                no: 2,
                account: "bob".into()
            }]
        );
        // The stated length is not what the body decodes to.
        let second = &posts.edges[1].node;
        assert_eq!(
            (
                second.text.as_str(),
                second.unreadable,
                second.reply_to,
                second.edited
            ),
            ("", true, 1, 12)
        );
        // A deleted post has no text and is not unreadable.
        let third = &posts.edges[2].node;
        assert_eq!(
            (third.text.as_str(), third.unreadable, third.deleted),
            ("", false, true)
        );
    }

    #[test]
    fn a_field_the_service_refused_is_null_beside_the_rest() {
        // An answer that is not asked for whole: the refused field null,
        // the others as they are.
        let partly = r#"{"data":{"membership":null,"staff":{"edges":[],"pageInfo":{"hasNextPage":false,"hasPreviousPage":false,"startCursor":null,"endCursor":null}}}}"#;
        let data = data(partly, false).unwrap();
        assert!(field::<Option<MembershipRow>>(&data, "membership")
            .unwrap()
            .is_none());
        assert!(
            page(&data, "staff", 0, |row: MemberRow| api::Member::from(row))
                .unwrap()
                .edges
                .is_empty()
        );
    }

    #[test]
    fn unseen_counts_what_is_after_the_mark() {
        assert_eq!(unseen(&[5, 6, 7], 0), 3);
        assert_eq!(unseen(&[5, 6, 7], 6), 1);
        assert_eq!(unseen(&[5, 6, 7], 7), 0);
        assert_eq!(unseen(&[], 3), 0);
    }
}
