//! The one module of query text and answer parsing: what is asked of
//! `favor`'s query service, and what its answers are in the interface's
//! types. Nothing else in the plugin, and nothing in a view, knows what an
//! answer looks like. It needs no host (the service's chain tests compile
//! this file and send exactly this text).
//!
//! A unit is its code and an amount a whole number, in what is asked and
//! in what is read: an argument is written as a number, and a number of an
//! answer is read as a JSON number and as nothing else. That is the ONE
//! form a 64-bit number of this service's answer has: the service answers
//! pql (pssz), and each host writes it out as a GraphQL answer with every
//! 64-bit integer a number, whatever its size (`clpsi`'s `pql.rs`, the
//! Supervisor's `host/pql.ts`, and psio's reader in the same mode in the
//! service's chain tests). Its digits in a string are refused. No amount
//! and no unit is read from a person's words here.
//!
//! Every list is the service's connection, passed through: its cursors and
//! its page info are the service's own, never made here. The one list the
//! service keeps oldest first and a view shows newest first (the history)
//! is asked for from its end and turned over ([`newest_first`]).

use crate::api;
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

/// The rows of a page when the list that is turned over is asked for with no size.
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

pub const TIE: &str = "peer unit shownToYou shownByYou youExtend theyExtend youAccept theyAccept canFlowToYou canFlowToThem yourFeePpm theirFeePpm yourForwarding theirForwarding";
/// The three lists of what was extended to the account and is not its own
/// tie, by the names of their fields: each is asked and read as `people` is.
pub const OFFERS: &str = "offers";
pub const OFFERS_FROM_OTHERS: &str = "offersFromOthers";
pub const PUT_ASIDE: &str = "putAside";
pub const ENTRY: &str = "id kind unit peer amount from to received sent earned memo time";
pub const REQUEST: &str = "hash unit amount expiresAt from";
pub const SETTINGS: &str = "requestOnly routingReady serverTime";
pub const QUOTE: &str = "payee unit amount fee total expiresAt reference encodedRoute";

/// What is selected of a connection whose rows are `row`.
pub fn connection(row: &str) -> String {
    format!("{{ edges {{ cursor node {{ {row} }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }}")
}

/// A connection field as query text: `name(<page>) { ... }`.
pub fn paged(name: &str, page: &Page, row: &str) -> String {
    let args = page_args(page);
    let args = args.trim_start_matches(", ");
    if args.is_empty() {
        format!("{name} {}", connection(row))
    } else {
        format!("{name}({args}) {}", connection(row))
    }
}

// ---------------------------------------------------------------------
// The fields, as query text

pub fn people(page: &Page) -> String {
    paged("people", page, TIE)
}

/// One of the lists of ties (`people`, [`OFFERS`], [`OFFERS_FROM_OTHERS`],
/// [`PUT_ASIDE`]), a page of it.
pub fn ties(list: &str, page: &Page) -> String {
    paged(list, page, TIE)
}

pub fn tie(peer: &str, unit: u16) -> String {
    format!("tie(peer: {}, unit: {unit}) {{ {TIE} }}", quoted(peer))
}

pub fn settings() -> String {
    format!("settings {{ {SETTINGS} }}")
}

/// The history, the caller's page turned to the service's order.
pub fn history(page: &Page) -> String {
    paged("history", &from_the_end(page), ENTRY)
}

pub fn requests(page: &Page) -> String {
    paged("requests", page, REQUEST)
}

/// The requests and, IN THE SAME ANSWER, the chain's own time at the block
/// they were read at ([`the_settings`]' `server_time`): what the expiry of
/// a kept secret is held against. Never the device's clock.
pub fn requests_at_the_chains_time(page: &Page) -> String {
    format!("{} {}", requests(page), settings())
}

/// Bytes as a query's TEXT takes them: psio's own text form of bytes (hex
/// digits, in quotes), which whoever compiles the text turns into the
/// bytes. What the service is sent, and what it answers with, is bytes.
pub fn bytes(bytes: &[u8]) -> String {
    format!("\"{}\"", psio::to_hex_lower(bytes))
}

pub fn quote(
    payee: &str,
    unit: u16,
    amount: u64,
    reference: &[u8; 16],
    request_secret: Option<&[u8; 32]>,
) -> String {
    let secret = request_secret.map_or_else(String::new, |secret| {
        format!(", requestSecret: {}", bytes(secret))
    });
    format!(
        "quote(payee: {}, unit: {unit}, amount: {amount}, reference: {}{secret}) {{ {QUOTE} }}",
        quoted(payee),
        bytes(reference)
    )
}

/// A whole query of these fields.
pub fn query(fields: &str) -> String {
    format!("query {{ {fields} }}")
}

// ---------------------------------------------------------------------
// The answers

/// The data of a GraphQL answer (`{"data":…,"errors":[{"message":…}]}`).
/// A field the service could not answer is the failure of the query, in
/// the service's words.
pub fn data(answer: &[u8]) -> Result<Value> {
    let mut answer: Value = serde_json::from_slice(answer)
        .map_err(|e| Error::new(format!("the favor service's answer: {e}")))?;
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
        Some(message) => Err(Error::new(message)),
        None if data.is_null() => Err(Error::new("the favor service gave no answer")),
        None => Ok(data),
    }
}

/// One field of the data, as `T`.
pub fn field<T: DeserializeOwned>(data: &Value, name: &str) -> Result<T> {
    let value = data.get(name).cloned().unwrap_or(Value::Null);
    serde_json::from_value(value)
        .map_err(|e| Error::new(format!("the favor service's answer, {name}: {e}")))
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

// A 64-bit number of an answer is a `u64` member, read by serde from a
// JSON number: no sign, no fraction, no exponent, and not its digits in a
// string.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TieRow {
    peer: String,
    unit: u16,
    shown_to_you: u64,
    shown_by_you: u64,
    you_extend: u64,
    they_extend: u64,
    you_accept: u64,
    they_accept: u64,
    can_flow_to_you: u64,
    can_flow_to_them: u64,
    your_fee_ppm: u32,
    their_fee_ppm: u32,
    your_forwarding: bool,
    their_forwarding: bool,
}

pub fn tie_of(row: TieRow) -> api::Tie {
    api::Tie {
        peer: row.peer,
        unit: row.unit,
        shown_to_you: row.shown_to_you,
        shown_by_you: row.shown_by_you,
        you_extend: row.you_extend,
        they_extend: row.they_extend,
        you_accept: row.you_accept,
        they_accept: row.they_accept,
        can_flow_to_you: row.can_flow_to_you,
        can_flow_to_them: row.can_flow_to_them,
        your_fee_ppm: row.your_fee_ppm,
        their_fee_ppm: row.their_fee_ppm,
        your_forwarding: row.your_forwarding,
        their_forwarding: row.their_forwarding,
    }
}

/// An entry's kind: one of the seven numbers (`favor_core::entry::Kind`).
/// Any other number is not an answer of the favor service's, and is
/// refused: nothing is read as an entry of some other kind.
fn a_kind<'de, D: serde::Deserializer<'de>>(value: D) -> std::result::Result<u8, D::Error> {
    let number = u8::deserialize(value)?;
    favor_core::entry::Kind::of_number(number)
        .map(|kind| kind.number())
        .ok_or_else(|| serde::de::Error::custom(favor_core::entry::NO_SUCH_KIND))
}

#[derive(Deserialize)]
pub struct EntryRow {
    id: u64,
    /// The kind's number.
    #[serde(deserialize_with = "a_kind")]
    kind: u8,
    unit: u16,
    peer: Option<String>,
    amount: u64,
    from: Option<String>,
    to: Option<String>,
    received: u64,
    sent: u64,
    earned: u64,
    memo: String,
    time: u32,
}

pub fn entry_of(row: EntryRow) -> api::Entry {
    api::Entry {
        id: row.id,
        kind: row.kind,
        unit: row.unit,
        peer: row.peer.unwrap_or_default(),
        amount: row.amount,
        from: row.from.unwrap_or_default(),
        to: row.to.unwrap_or_default(),
        received: row.received,
        sent: row.sent,
        earned: row.earned,
        memo: row.memo,
        time: row.time,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestRow {
    /// The request's name: a list of 32 bytes.
    hash: [u8; 32],
    unit: u16,
    amount: u64,
    expires_at: u32,
    from: Option<String>,
}

/// The request, without what only this device knows (its secret).
pub fn request_of(row: RequestRow) -> api::Request {
    api::Request {
        hash: row.hash,
        unit: row.unit,
        amount: row.amount,
        expires_at: row.expires_at,
        from: row.from.unwrap_or_default(),
        secret: None,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsRow {
    request_only: bool,
    routing_ready: bool,
    server_time: u32,
}

pub fn settings_of(row: SettingsRow) -> api::Settings {
    api::Settings {
        request_only: row.request_only,
        routing_ready: row.routing_ready,
        server_time: row.server_time,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteRow {
    payee: String,
    unit: u16,
    amount: u64,
    fee: u64,
    total: u64,
    expires_at: u32,
    /// The reference: a list of 16 bytes.
    reference: [u8; 16],
    /// The sealed way: a list of bytes.
    encoded_route: Vec<u8>,
}

pub fn quote_of(row: QuoteRow) -> api::Quote {
    api::Quote {
        payee: row.payee,
        unit: row.unit,
        amount: row.amount,
        fee: row.fee,
        total: row.total,
        expires_at: row.expires_at,
        reference: row.reference,
        encoded_route: row.encoded_route,
    }
}

// ---------------------------------------------------------------------
// The fields of an answer, in the interface's types

pub fn people_of(data: &Value, block: u32) -> Result<Connection<api::Tie>> {
    page(data, "people", block, tie_of)
}

/// A page of one of the lists of ties, by its field's name.
pub fn ties_of(data: &Value, list: &str, block: u32) -> Result<Connection<api::Tie>> {
    page(data, list, block, tie_of)
}

pub fn the_tie(data: &Value) -> Result<Option<api::Tie>> {
    Ok(field::<Option<TieRow>>(data, "tie")?.map(tie_of))
}

pub fn the_settings(data: &Value) -> Result<api::Settings> {
    Ok(settings_of(field(data, "settings")?))
}

/// The history, in the caller's order (the newest first).
pub fn history_of(data: &Value, block: u32) -> Result<Connection<api::Entry>> {
    Ok(newest_first(page(data, "history", block, entry_of)?))
}

pub fn requests_of(data: &Value, block: u32) -> Result<Connection<api::Request>> {
    page(data, "requests", block, request_of)
}

pub fn the_quote(data: &Value) -> Result<api::Quote> {
    Ok(quote_of(field(data, "quote")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_asked_for_as_it_was_given() {
        assert_eq!(
            people(&Page::default()),
            format!("people {}", connection(TIE))
        );
        assert!(
            people(&Page::after(5, "ab\"c")).starts_with("people(first: 5, after: \"ab\\\"c\") {")
        );
        assert!(requests(&Page::before(3, "00")).starts_with("requests(last: 3, before: \"00\") {"));
        assert_eq!(
            tie("bob", 1002),
            format!("tie(peer: \"bob\", unit: 1002) {{ {TIE} }}")
        );
        // The lists of what was extended are asked as the people are,
        // each by its own field.
        assert_eq!(
            ties(OFFERS, &Page::default()),
            format!("offers {}", connection(TIE))
        );
        assert!(ties(OFFERS_FROM_OTHERS, &Page::after(5, "0a"))
            .starts_with("offersFromOthers(first: 5, after: \"0a\") {"));
        assert!(ties(PUT_ASIDE, &Page::before(3, "00"))
            .starts_with("putAside(last: 3, before: \"00\") {"));
        assert!(TIE.contains("youAccept theyAccept"));
        // A unit and an amount are numbers in the text, never quoted; the
        // reference is its 16 bytes, in psio's text form of bytes.
        let reference: [u8; 16] = std::array::from_fn(|at| at as u8 * 17);
        assert!(quote("bob", 1002, 150_000_000, &reference, None).starts_with(
            "quote(payee: \"bob\", unit: 1002, amount: 150000000, reference: \"00112233445566778899aabbccddeeff\") {"
        ));
        // A request's secret is its bytes: in a query's text, psio's
        // text form of them.
        let mut secret = [0u8; 32];
        (secret[0], secret[1], secret[31]) = (1, 255, 7);
        assert!(quote("bob", 840, 9_000_000_000_000_000, &reference, Some(&secret))
            .contains(&format!("unit: 840, amount: 9000000000000000, reference: \"00112233445566778899aabbccddeeff\", requestSecret: \"01ff{}07\")", "00".repeat(29))));
    }

    #[test]
    fn the_history_is_asked_for_from_its_end_and_turned_over() {
        // The newest five: the service's last five.
        assert!(history(&Page::first(5)).starts_with("history(last: 5) {"));
        // Older ones: before the cursor the page ended with.
        assert!(history(&Page::after(5, "0000000000000003"))
            .starts_with("history(last: 5, before: \"0000000000000003\") {"));
        assert!(history(&Page::default()).starts_with("history(last: 25) {"));

        let entry = |id: u32| {
            format!(
                r#"{{"cursor":"c{id}","node":{{"id":{id},"kind":1,"unit":1002,"peer":"bob","amount":100000000,"from":null,"to":"bob","received":100000000,"sent":100000000,"earned":0,"memo":"","time":7}}}}"#
            )
        };
        let answer = format!(
            r#"{{"data":{{"history":{{"edges":[{},{}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":true,"startCursor":"c4","endCursor":"c5"}}}}}}}}"#,
            entry(4),
            entry(5)
        );
        let page = history_of(&data(answer.as_bytes()).unwrap(), 9).unwrap();
        assert_eq!(
            page.edges
                .iter()
                .map(|edge| edge.node.id)
                .collect::<Vec<_>>(),
            [5, 4]
        );
        assert_eq!(page.edges[0].node.kind, api::kind::SHOWN_TO_YOU);
        assert_eq!(page.edges[0].node.from, "");
        assert_eq!(page.edges[0].node.to, "bob");
        assert_eq!(
            (page.edges[0].node.unit, page.edges[0].node.amount),
            (1002, 100_000_000)
        );
        assert_eq!(page.block, 9);
        // "Next" is older: the service had rows before these.
        assert_eq!(
            page.page_info,
            PageInfo {
                has_next_page: true,
                has_previous_page: false,
                start_cursor: "c5".into(),
                end_cursor: "c4".into()
            }
        );
    }

    /// An entry's kind is one of the seven numbers: an answer that has
    /// any other is refused, and is not read as an entry of some kind.
    #[test]
    fn an_entry_of_no_kind_is_refused() {
        let history = |kind: u32| {
            format!(
                r#"{{"data":{{"history":{{"edges":[{{"cursor":"c1","node":{{"id":1,"kind":{kind},"unit":840,"peer":"bob","amount":5,"from":"bob","to":null,"received":5,"sent":0,"earned":0,"memo":"","time":7}}}}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false,"startCursor":"c1","endCursor":"c1"}}}}}}}}"#
            )
        };
        for kind in 1..=7 {
            let page = history_of(&data(history(kind).as_bytes()).unwrap(), 0).unwrap();
            assert_eq!(u32::from(page.edges[0].node.kind), kind);
        }
        for kind in [0, 8, 200, 255, 256] {
            assert!(
                history_of(&data(history(kind).as_bytes()).unwrap(), 0).is_err(),
                "{kind}"
            );
        }
    }

    /// An entry's number is a number, as every 64-bit number of an
    /// answer is: its digits in a string are refused.
    #[test]
    fn an_entrys_number_is_a_number_and_its_digits_are_refused() {
        let history = |id: &str| {
            format!(
                r#"{{"data":{{"history":{{"edges":[{{"cursor":"c1","node":{{"id":{id},"kind":1,"unit":840,"peer":"bob","amount":5,"from":null,"to":"bob","received":5,"sent":5,"earned":0,"memo":"","time":7}}}}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false,"startCursor":"c1","endCursor":"c1"}}}}}}}}"#
            )
        };
        let read = |id: &str| history_of(&data(history(id).as_bytes()).unwrap(), 0);
        assert_eq!(read("7").unwrap().edges[0].node.id, 7);
        assert_eq!(
            read("18446744073709551615").unwrap().edges[0].node.id,
            u64::MAX
        );
        for bad in ["\"7\"", "7.0", "-7", "null", "\"\""] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_number_of_an_answer_is_read_as_a_number_and_as_nothing_else() {
        let tie = |figures: &str| {
            format!(
                r#"{{"data":{{"tie":{{"peer":"bob","unit":840,{figures},"youAccept":9000000000000000,"theyAccept":25,"yourFeePpm":0,"theirFeePpm":250,"yourForwarding":true,"theirForwarding":false}}}}}}"#
            )
        };
        // As numbers: the one form the hosts write a 64-bit number of this
        // service's answer in, whatever its size. The largest there is,
        // 2^64 - 1, is exact, and so is what can flow across a tie both of
        // whose sides extend the most (more than 2^53).
        let numbers = tie(
            r#""shownToYou":150,"shownByYou":0,"youExtend":0,"theyExtend":9000000000000000,"canFlowToYou":18000000000000000,"canFlowToThem":18446744073709551615"#,
        );
        let read = the_tie(&data(numbers.as_bytes()).unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            read,
            api::Tie {
                peer: "bob".into(),
                unit: 840,
                shown_to_you: 150,
                shown_by_you: 0,
                you_extend: 0,
                they_extend: 9_000_000_000_000_000,
                you_accept: api::ACCEPT_ALL,
                they_accept: 25,
                can_flow_to_you: 18_000_000_000_000_000,
                can_flow_to_them: u64::MAX,
                your_fee_ppm: 0,
                their_fee_ppm: 250,
                your_forwarding: true,
                their_forwarding: false,
            }
        );
        // The same figures as their digits in a string are NOT read: no
        // host writes this service's answer so, and one form is the form.
        for (figure, value) in [
            ("shownToYou", "150"),
            ("shownByYou", "0"),
            ("youExtend", "0"),
            ("theyExtend", "9000000000000000"),
            ("youAccept", "9000000000000000"),
            ("theyAccept", "25"),
            ("canFlowToYou", "18000000000000000"),
            ("canFlowToThem", "18446744073709551615"),
        ] {
            let digits = numbers.replace(
                &format!("\"{figure}\":{value}"),
                &format!("\"{figure}\":\"{value}\""),
            );
            assert_ne!(digits, numbers);
            assert!(
                the_tie(&data(digits.as_bytes()).unwrap()).is_err(),
                "{figure} as digits"
            );
        }
        // Anything else is no amount either: a fraction, a sign, an
        // exponent, words, a number too large, a leading zero, nothing.
        for bad in [
            "1.5",
            "1.0",
            "1e3",
            "\"1.5\"",
            "-1",
            "\"-1\"",
            "\"1e3\"",
            "\"\"",
            "\"12 USD\"",
            "\"007\"",
            "\"7\"",
            "\"18446744073709551616\"",
            "18446744073709551616",
            "null",
            "true",
        ] {
            let answer = tie(&format!(
                r#""shownToYou":{bad},"shownByYou":0,"youExtend":0,"theyExtend":0,"canFlowToYou":0,"canFlowToThem":0"#
            ));
            assert!(the_tie(&data(answer.as_bytes()).unwrap()).is_err(), "{bad}");
        }
        // A unit is a number of 16 bits and nothing else.
        for bad in ["\"USD\"", "\"840\"", "65536", "-1"] {
            let answer = tie(
                r#""shownToYou":0,"shownByYou":0,"youExtend":0,"theyExtend":0,"canFlowToYou":0,"canFlowToThem":0"#,
            )
            .replace("\"unit\":840", &format!("\"unit\":{bad}"));
            assert!(the_tie(&data(answer.as_bytes()).unwrap()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_quote_is_read_with_its_sealed_way_as_bytes() {
        let route: Vec<u8> = (0..491u32).map(|n| (n % 251) as u8).collect();
        let answer = format!(
            r#"{{"data":{{"quote":{{"payee":"bob","unit":1000,"amount":100000,"fee":1000,"total":101000,"expiresAt":99,"reference":{},"encodedRoute":{}}}}}}}"#,
            serde_json::to_string(&[5u8; 16]).unwrap(),
            serde_json::to_string(&route).unwrap()
        );
        let quote = the_quote(&data(answer.as_bytes()).unwrap()).unwrap();
        assert_eq!(
            quote,
            api::Quote {
                payee: "bob".into(),
                unit: 1000,
                amount: 100_000,
                fee: 1_000,
                total: 101_000,
                expires_at: 99,
                reference: [5; 16],
                encoded_route: route,
            }
        );
        // An amount as its digits in a string is no quote.
        let digits = answer.replace("\"fee\":1000", "\"fee\":\"1000\"");
        assert_ne!(digits, answer);
        assert!(the_quote(&data(digits.as_bytes()).unwrap()).is_err());
        // Text where the bytes belong is no quote.
        let text = answer.replace("\"encodedRoute\":[", "\"encodedRoute\":\"00\",\"x\":[");
        assert!(the_quote(&data(text.as_bytes()).unwrap()).is_err());
        // And so is text, or bytes of another length, where the reference belongs.
        for bad in ["\"ref-00000001\"", "[5,5,5]"] {
            let text = answer.replace(
                &format!(
                    "\"reference\":{}",
                    serde_json::to_string(&[5u8; 16]).unwrap()
                ),
                &format!("\"reference\":{bad}"),
            );
            assert!(the_quote(&data(text.as_bytes()).unwrap()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_refused_field_is_the_failure_in_the_services_words() {
        let refused = br#"{"data":{"people":null},"errors":[{"message":"Sign in to Favor to see the favors you have given and been shown","path":["people"]}]}"#;
        assert_eq!(
            data(refused).unwrap_err().text(),
            "Sign in to Favor to see the favors you have given and been shown"
        );
        assert!(data(br#"{"data":null}"#).is_err());
        assert!(data(b"not json").is_err());
        let none = data(br#"{"data":{"tie":null}}"#).unwrap();
        assert_eq!(the_tie(&none).unwrap(), None);
    }
}
