//! A PAGE IS ANSWERED IN KIND (`reflect`): what comes out to a page that
//! takes byte values as bytes, a method's result and an event's arguments,
//! has its byte values BESIDE the JSON, each at its marker, and none of
//! them as text.
//!
//! An event comes out in the forms the views of its app take it in: as
//! JSON, bytes as hex text in it, which is all there was; in kind; or both.
//!
//! What comes out is bounded by its sizes and by no count: its byte values
//! together, and its JSON with the markers in it.

use psibase_broker::reflect::{
    are_event_forms, event_args, Beside, Reflect, EVENTS_AS_JSON, EVENTS_IN_KIND, MAX_BESIDE_BYTES,
    MAX_BESIDE_JSON,
};
use psibase_client_plugin::interface;
use psio::pssz::schema_ir::SchemaBuilder;
use psio::pssz::BoundedList;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

type B8 = BoundedList<u8, 8>;
type B64 = BoundedList<u8, 64>;

/// A bytes place of each kind (any count; exactly 4, 16, 20 and 32; at most
/// 8 and 64), beside a text and a number.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kinds {
    pub free: Vec<u8>,
    pub f4: [u8; 4],
    pub f16: [u8; 16],
    pub f20: [u8; 20],
    pub f32: [u8; 32],
    pub b8: B8,
    pub b64: B64,
    pub text: String,
    pub n: u64,
}

/// Byte values, as many as there are, beside a text of any length.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Filled {
    pub list: Vec<Vec<u8>>,
    pub text: String,
}

interface! {
    pub trait Api = "kind" {
        fn kinds(v: Kinds) -> Kinds;
        // No bytes place in the arguments; one that may be absent; no
        // arguments.
        fn plain(n: u32, text: String) -> Kinds;
        fn maybe(v: Option<Vec<u8>>, w: Option<[u8; 4]>, n: u32) -> Kinds;
        fn none() -> Kinds;
        fn list(count: u32) -> Vec<Vec<u8>>;
        fn ids(count: u32) -> Vec<[u8; 36]>;
        fn filled(count: u32) -> Filled;
    }
}

interface! {
    pub trait Events = "kind.events" {
        fn kinds(v: Kinds, n: u32);
        fn plain(n: u32, text: String);
        fn blob(bytes: Vec<u8>, text: String);
        fn list(v: Vec<Vec<u8>>);
        fn ids(v: Vec<[u8; 36]>);
        fn filled(v: Filled);
    }
}

fn reflect() -> Reflect {
    let mut builder = SchemaBuilder::new();
    builder.insert_interface::<api::Tag>().unwrap();
    builder.insert_argument_lists::<api::Tag>().unwrap();
    builder.insert_interface::<events::Tag>().unwrap();
    builder.insert_argument_lists::<events::Tag>().unwrap();
    Reflect::of("kind", builder.finish()).unwrap()
}

/// `count` bytes from `first` on, each another than the one before it.
fn bytes(first: u8, count: usize) -> Vec<u8> {
    (0..count)
        .map(|i| first.wrapping_add((i * 7) as u8))
        .collect()
}

fn fixed<const N: usize>(first: u8) -> [u8; N] {
    bytes(first, N).try_into().unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// A value of each kind, no two the same.
fn kinds() -> Kinds {
    Kinds {
        free: bytes(1, 3),
        f4: fixed(2),
        f16: fixed(3),
        f20: fixed(4),
        f32: fixed(5),
        b8: B8::try_from_vec(bytes(6, 8)).unwrap(),
        b64: B64::try_from_vec(bytes(7, 21)).unwrap(),
        text: "of every kind".to_string(),
        n: 7,
    }
}

/// The byte values of `v`, in the order its JSON has them.
fn values_of(v: &Kinds) -> Vec<Vec<u8>> {
    vec![
        v.free.clone(),
        v.f4.to_vec(),
        v.f16.to_vec(),
        v.f20.to_vec(),
        v.f32.to_vec(),
        v.b8.0.clone(),
        v.b64.0.clone(),
    ]
}

/// `plain` (JSON with byte values as hex text) with the marker of the value
/// `n` where the hex of `values[n]` stands; each stands there once.
fn marked(plain: &str, marker: &str, values: &[Vec<u8>]) -> String {
    values
        .iter()
        .enumerate()
        .fold(plain.to_string(), |text, (n, value)| {
            let hex = format!("\"{}\"", hex(value));
            assert_eq!(text.matches(&hex).count(), 1, "{hex} in {text}");
            text.replace(&hex, &format!("\"{marker}{n:08X}\""))
        })
}

/// `json` (what was handed over in kind) with each marker's byte value
/// back at its place as hex text: what a reader with the values makes of it.
fn put_back(out: &Beside) -> String {
    let mark = format!("\"{}", out.marker);
    let mut parts = out.json.split(&mark);
    let mut text = parts.next().unwrap_or_default().to_string();
    let mut named = vec![false; out.bytes.len()];
    for part in parts {
        // (After the marker: the value's number, 8 hex digits, and the quote.)
        let n = usize::from_str_radix(&part[..8], 16).unwrap();
        assert!(!named[n], "the value {n} is named twice");
        named[n] = true;
        assert_eq!(&part[8..9], "\"", "after the marker of the value {n}");
        text.push('"');
        text.push_str(&hex(&out.bytes[n]));
        text.push_str(&part[8..]);
    }
    assert!(named.iter().all(|named| *named), "a value no marker names");
    text
}

fn null() -> (String, Vec<Vec<u8>>) {
    ("null".to_string(), Vec::new())
}

fn said(out: anyhow::Result<Beside>) -> String {
    format!("{:#}", out.unwrap_err())
}

// ---------------------------------------------------------------------
// An event in kind.

#[test]
fn an_events_byte_values_are_beside_its_json_each_at_its_marker() {
    let reflect = reflect();
    let v = kinds();
    let values = values_of(&v);
    let body = psio::to_pssz(&(v, 5u32));
    let plain = reflect.event_args_json("kinds", &body);
    let out = reflect.event_args_json_beside("kinds", &body).unwrap();
    assert_eq!(
        (out.json.as_str(), &out.bytes),
        (marked(&plain, &out.marker, &values).as_str(), &values)
    );
}

#[test]
fn an_event_with_no_byte_value_is_in_kind_the_json_it_is_and_no_values() {
    let reflect = reflect();
    let body = psio::to_pssz(&(5u32, "said".to_string()));
    let out = reflect.event_args_json_beside("plain", &body).unwrap();
    assert_eq!(
        (out.json.as_str(), out.bytes.len()),
        ("{\"n\":5,\"text\":\"said\"}", 0)
    );
}

#[test]
fn an_event_the_schema_does_not_know_is_null_in_kind_as_in_json() {
    let reflect = reflect();
    let body = psio::to_pssz(&(bytes(1, 16), "t".to_string()));
    let out = reflect.event_args_json_beside("unheard", &body).unwrap();
    assert_eq!((out.json, out.bytes), null());
}

#[test]
fn an_event_whose_packed_arguments_are_not_read_is_refused_in_words_in_kind() {
    let why = said(reflect().event_args_json_beside("blob", &[0xFF; 3]));
    assert!(
        why.starts_with("the arguments of the event blob: "),
        "{why}"
    );
}

// ---------------------------------------------------------------------
// The forms an event comes out in.

#[test]
fn an_event_comes_out_in_each_form_asked_for_and_in_no_other() {
    let reflect = reflect();
    let value = bytes(9, 16);
    let body = psio::to_pssz(&(value.clone(), "t".to_string()));
    let json = format!("{{\"bytes\":\"{}\",\"text\":\"t\"}}", hex(&value));
    let in_kind = reflect.event_args_json_beside("blob", &body).unwrap();
    assert_eq!(in_kind.bytes, vec![value]);
    // (The forms by their numbers: a host that is not Rust says them so.)
    for (forms, as_json, kind) in [
        (0, None, None),
        (1, Some(&json), None),
        (2, None, Some(&in_kind)),
        (3, Some(&json), Some(&in_kind)),
    ] {
        let out = event_args(Some(&reflect), "blob", &body, forms);
        assert_eq!(
            (out.json.as_ref(), out.in_kind.as_ref(), out.refused),
            (as_json, kind, None),
            "the forms {forms}"
        );
    }
}

#[test]
fn only_the_two_forms_and_none_are_forms_of_an_event() {
    let taken: Vec<u32> = (0..=9)
        .chain([16, 256, u32::MAX])
        .filter(|forms| are_event_forms(*forms))
        .collect();
    assert_eq!(taken, [0, 1, 2, 3]);
}

#[test]
fn an_event_of_an_app_with_no_plugin_is_null_in_each_form() {
    let body = psio::to_pssz(&(bytes(1, 16), "t".to_string()));
    let out = event_args(None, "blob", &body, EVENTS_AS_JSON | EVENTS_IN_KIND);
    assert_eq!(
        (
            out.json.as_deref(),
            out.in_kind.map(|b| (b.json, b.bytes)),
            out.refused
        ),
        (Some("null"), Some(null()), None)
    );
}

#[test]
fn an_event_that_cannot_be_given_in_kind_is_null_there_says_why_and_is_no_text_instead() {
    let reflect = reflect();
    let both = EVENTS_AS_JSON | EVENTS_IN_KIND;
    // Its byte values are more than is taken together: as JSON it is as ever.
    let big = vec![0xABu8; MAX_BESIDE_BYTES + 1];
    let body = psio::to_pssz(&(big, "t".to_string()));
    let out = event_args(Some(&reflect), "blob", &body, both);
    assert_eq!(
        out.json.as_ref().map(String::len),
        Some("{\"bytes\":\"\",\"text\":\"t\"}".len() + 2 * (MAX_BESIDE_BYTES + 1))
    );
    assert_eq!(out.in_kind.map(|b| (b.json, b.bytes)), Some(null()));
    assert_eq!(
        out.refused.as_deref(),
        Some(
            "the arguments of the event blob: byte values of 8388609 bytes together are more \
             than is taken (8388608 bytes)"
        )
    );
    // Its packed arguments are not read: null in each form, and why.
    let out = event_args(Some(&reflect), "blob", &[0xFF; 3], both);
    assert_eq!(
        (out.json.as_deref(), out.in_kind.map(|b| (b.json, b.bytes))),
        (Some("null"), Some(null()))
    );
    let why = out.refused.unwrap_or_default();
    assert!(
        why.starts_with("the arguments of the event blob: "),
        "{why}"
    );
}

// ---------------------------------------------------------------------
// What comes out is bounded by its sizes, and by no count.

/// `count` byte values of `len` bytes, each another.
fn many(count: usize, len: usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|n| (0..len).map(|i| (n * 31 + i * 7 + n / 251) as u8).collect())
        .collect()
}

#[test]
fn a_result_and_an_event_of_65_and_of_thousands_of_byte_values_come_out_whole() {
    let reflect = reflect();
    for count in [65, 5000] {
        // Values of any count, and of none.
        let list: Vec<Vec<u8>> = many(count, 9)
            .into_iter()
            .enumerate()
            .map(|(n, value)| value[..n % 10].to_vec())
            .collect();
        // Values of a fixed count (a folder's entries: ids of 36 bytes).
        let ids: Vec<[u8; 36]> = many(count, 36)
            .into_iter()
            .map(|value| value.try_into().unwrap())
            .collect();
        let id_values: Vec<Vec<u8>> = ids.iter().map(|id| id.to_vec()).collect();

        let body = psio::to_pssz(&list);
        let out = reflect.result_json_beside("list", &body).unwrap();
        assert_eq!(out.bytes, list, "a result of {count} values");
        assert_eq!(reflect.result_body("list", &put_back(&out)).unwrap(), body);

        let body = psio::to_pssz(&ids);
        let out = reflect.result_json_beside("ids", &body).unwrap();
        assert_eq!(out.bytes, id_values, "a result of {count} ids");
        assert_eq!(reflect.result_body("ids", &put_back(&out)).unwrap(), body);

        let body = psio::to_pssz(&(list.clone(),));
        let out = reflect.event_args_json_beside("list", &body).unwrap();
        assert_eq!(out.bytes, list, "an event of {count} values");
        assert_eq!(reflect.event_body("list", &put_back(&out)).unwrap(), body);

        let body = psio::to_pssz(&(ids,));
        let out = reflect.event_args_json_beside("ids", &body).unwrap();
        assert_eq!(out.bytes, id_values, "an event of {count} ids");
        assert_eq!(reflect.event_body("ids", &put_back(&out)).unwrap(), body);
    }
}

#[test]
fn what_comes_out_holds_8_mib_of_byte_values_together_and_not_a_byte_more() {
    let reflect = reflect();
    let half = MAX_BESIDE_BYTES / 2;
    let at = vec![vec![1u8; half], vec![2u8; half]];
    let over = vec![vec![1u8; half], vec![2u8; half + 1]];
    let words = "byte values of 8388609 bytes together are more than is taken (8388608 bytes)";

    let out = reflect
        .result_json_beside("list", &psio::to_pssz(&at))
        .unwrap();
    assert_eq!(out.bytes, at);
    assert_eq!(
        said(reflect.result_json_beside("list", &psio::to_pssz(&over))),
        format!("the result of list: {words}")
    );

    let out = reflect
        .event_args_json_beside("list", &psio::to_pssz(&(at.clone(),)))
        .unwrap();
    assert_eq!(out.bytes, at);
    assert_eq!(
        said(reflect.event_args_json_beside("list", &psio::to_pssz(&(over,)))),
        format!("the arguments of the event list: {words}")
    );
}

/// 100,000 byte values of no bytes, and a text that makes the JSON handed
/// over in kind `json` bytes: `{"list":[` a marker a value `],"text":"`
/// the text `"}`.
fn filled_to(json: usize) -> Filled {
    let count = 100_000;
    let around = "{\"list\":[],\"text\":\"\"}".len();
    let markers = count * 42 + (count - 1);
    Filled {
        list: vec![Vec::new(); count],
        text: "a".repeat(json - around - markers),
    }
}

#[test]
fn what_comes_out_holds_16_mib_of_json_with_its_markers_and_not_a_byte_more() {
    let reflect = reflect();
    let at = filled_to(MAX_BESIDE_JSON);
    let over = filled_to(MAX_BESIDE_JSON + 1);
    let words = "its JSON of 16777217 bytes, with the markers of its 100000 byte values, is more \
                 than is handed over (16777216 bytes)";

    let out = reflect
        .result_json_beside("filled", &psio::to_pssz(&at))
        .unwrap();
    assert_eq!(
        (out.json.len(), out.bytes.len()),
        (MAX_BESIDE_JSON, 100_000)
    );
    assert_eq!(
        said(reflect.result_json_beside("filled", &psio::to_pssz(&over))),
        format!("the result of filled: {words}")
    );
}

#[test]
fn an_event_over_the_json_bound_is_null_in_kind_and_says_why() {
    let reflect = reflect();
    // (An event's arguments are an object by name: `{"v":` and `}` are 6
    // of its JSON.)
    let at = filled_to(MAX_BESIDE_JSON - 6);
    let over = filled_to(MAX_BESIDE_JSON - 5);
    let out = event_args(
        Some(&reflect),
        "filled",
        &psio::to_pssz(&(at,)),
        EVENTS_IN_KIND,
    );
    assert_eq!(
        (
            out.in_kind.map(|b| (b.json.len(), b.bytes.len())),
            out.refused
        ),
        (Some((MAX_BESIDE_JSON, 100_000)), None)
    );
    let out = event_args(
        Some(&reflect),
        "filled",
        &psio::to_pssz(&(over,)),
        EVENTS_IN_KIND,
    );
    assert_eq!(
        (out.json, out.in_kind.map(|b| (b.json, b.bytes))),
        (None, Some(null()))
    );
    assert_eq!(
        out.refused.as_deref(),
        Some(
            "the arguments of the event filled: its JSON of 16777217 bytes, with the markers of \
             its 100000 byte values, is more than is handed over (16777216 bytes)"
        )
    );
}

// ---------------------------------------------------------------------
// A call with no byte value of its own, asked in kind: a marker, and no
// value beside. (WHICH call is answered in kind is the host's to say, at
// the wasm boundary: one made with `call_beside`, whatever it hands. What
// such a call is packed as, and what its result is given as, is this.)

const MARK: &str = "00112233445566778899AABBCCDDEEFF";

#[test]
fn a_call_with_a_marker_and_no_values_is_taken_and_packed_as_the_plain_call_is() {
    let reflect = reflect();
    let absent = psio::to_pssz(&(None::<Vec<u8>>, None::<[u8; 4]>, 1u32));
    for (method, json, packed) in [
        // No bytes place in the arguments.
        (
            "plain",
            "{\"n\":5,\"text\":\"said\"}",
            psio::to_pssz(&(5u32, "said".to_string())),
        ),
        // A bytes place that is absent: said so, and left out.
        ("maybe", "{\"v\":null,\"w\":null,\"n\":1}", absent.clone()),
        ("maybe", "{\"n\":1}", absent),
        // No arguments: as an empty object, and as no text at all.
        ("none", "{}", reflect.request_body("none", "{}").unwrap()),
        ("none", "", reflect.request_body("none", "").unwrap()),
    ] {
        let body = reflect
            .request_body_beside(method, json, MARK, Vec::new())
            .map_err(|e| format!("{e:#}"));
        assert_eq!(body, Ok(packed), "{method} called with {json:?}");
    }
}

#[test]
fn the_result_of_a_call_that_handed_no_bytes_has_its_byte_values_beside() {
    let reflect = reflect();
    let v = kinds();
    let values = values_of(&v);
    let body = psio::to_pssz(&v);
    for method in ["plain", "maybe", "none"] {
        let plain = reflect.result_json(method, &body).unwrap();
        let out = reflect.result_json_beside(method, &body).unwrap();
        assert_eq!(
            (out.json.as_str(), &out.bytes),
            (marked(&plain, &out.marker, &values).as_str(), &values),
            "the result of {method}"
        );
    }
}
