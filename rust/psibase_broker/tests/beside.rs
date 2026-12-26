//! A call's byte values BESIDE its JSON (`reflect`): each takes the place of
//! its marker only where the method takes bytes; the same form carries a
//! result's byte values back.

use psibase_broker::reflect::{Reflect, MAX_BESIDE_BYTES, MAX_BESIDE_VALUES};
use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    pub name: String,
    pub image: Vec<u8>,
    pub thumb: Option<Vec<u8>>,
    pub hash: [u8; 20],
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Loose {
    pub note: Option<String>,
}

interface! {
    pub trait Api = "box" {
        fn put(image: Vec<u8>, name: String) -> Vec<u8>;
        fn two(a: Vec<u8>, b: Option<Vec<u8>>, loose: Loose) -> Kept;
        fn text(name: String) -> String;
        fn texts(names: Vec<String>) -> Vec<String>;
        fn hash(h: [u8; 20]) -> u32;
        fn none();
    }
}

const MARK: &str = "00112233445566778899AABBCCDDEEFF";

fn reflect() -> Reflect {
    let mut builder = psio::pssz::schema_ir::SchemaBuilder::new();
    builder.insert_interface::<api::Tag>().unwrap();
    builder.insert_argument_lists::<api::Tag>().unwrap();
    Reflect::of("box", builder.finish()).unwrap()
}

fn mark(n: u32) -> String {
    format!("\"{MARK}{n:08X}\"")
}

fn refused(r: anyhow::Result<Vec<u8>>) -> String {
    format!("{:#}", r.expect_err("it is refused"))
}

#[test]
fn a_byte_value_beside_the_json_is_packed_as_the_bytes_it_is() {
    let image: Vec<u8> = (0..=255u8).chain([0, 255, 10, 13]).collect();
    let json = format!("{{\"image\":{},\"name\":\"me\"}}", mark(0));
    let body = reflect()
        .request_body_beside("put", &json, MARK, vec![image.clone()])
        .unwrap();
    assert_eq!(body, psio::to_pssz(&(image, "me".to_string())));
}

#[test]
fn each_value_goes_to_the_place_of_its_own_marker() {
    // (The markers stand in the other order than the values came in.)
    let json = format!("{{\"a\":{},\"b\":{},\"loose\":{{}}}}", mark(1), mark(0));
    let body = reflect()
        .request_body_beside("two", &json, MARK, vec![vec![1, 2, 3], vec![9]])
        .unwrap();
    assert_eq!(
        body,
        psio::to_pssz(&(vec![9u8], Some(vec![1u8, 2, 3]), Loose::default()))
    );
}

#[test]
fn hex_text_in_the_json_is_read_as_before_also_beside_a_byte_value() {
    let json = format!("{{\"a\":\"0A0B\",\"b\":{},\"loose\":{{}}}}", mark(0));
    let body = reflect()
        .request_body_beside("two", &json, MARK, vec![vec![7]])
        .unwrap();
    assert_eq!(
        body,
        psio::to_pssz(&(vec![10u8, 11], Some(vec![7u8]), Loose::default()))
    );
    // And with none beside, the body is what the plain form gives.
    let plain = "{\"image\":\"0A0B\",\"name\":\"me\"}";
    assert_eq!(
        reflect()
            .request_body_beside("put", plain, MARK, vec![])
            .unwrap(),
        reflect().request_body("put", plain).unwrap()
    );
}

#[test]
fn a_marker_where_the_method_takes_text_is_refused() {
    let json = format!("{{\"name\":{}}}", mark(0));
    let why = refused(reflect().request_body_beside("text", &json, MARK, vec![vec![1]]));
    assert!(
        why.contains("a byte value was sent where text is taken"),
        "{why}"
    );
    // In a list of texts as well.
    let json = format!("{{\"names\":[\"a\",{}]}}", mark(0));
    let why = refused(reflect().request_body_beside("texts", &json, MARK, vec![vec![1]]));
    assert!(
        why.contains("a byte value was sent where text is taken"),
        "{why}"
    );
}

#[test]
fn a_marker_where_the_method_takes_nothing_of_that_name_is_refused() {
    // (An unknown member is skipped by the reader: the value it named is then left over.)
    let json = format!(
        "{{\"loose\":{{\"other\":{}}},\"a\":\"\",\"b\":null}}",
        mark(0)
    );
    let why = refused(reflect().request_body_beside("two", &json, MARK, vec![vec![1]]));
    assert!(
        why.contains("the byte value 0 was sent where the method takes no bytes"),
        "{why}"
    );
    let why = refused(reflect().request_body_beside("none", "{}", MARK, vec![vec![1]]));
    assert!(
        why.contains("the byte value 0 was sent where the method takes no bytes"),
        "{why}"
    );
}

#[test]
fn a_value_beside_of_another_count_than_its_fixed_place_takes_is_refused() {
    let json = format!("{{\"h\":{}}}", mark(0));
    // (20 bytes: as many as a marker is; the value beside is not. More of this: beside_counts.rs.)
    let why = refused(reflect().request_body_beside("hash", &json, MARK, vec![vec![1, 2]]));
    assert!(
        why.contains("the arguments of hash")
            && why.contains("`h` takes exactly 20 bytes, and 2 bytes came"),
        "{why}"
    );
    // (And 20 bytes beside are those 20 bytes.)
    let body = reflect()
        .request_body_beside("hash", &json, MARK, vec![vec![5; 20]])
        .unwrap();
    assert_eq!(body, psio::to_pssz(&([5u8; 20],)));
}

#[test]
fn a_marker_that_names_no_value_or_one_twice_is_refused() {
    let json = format!("{{\"image\":{},\"name\":\"me\"}}", mark(1));
    let why = refused(reflect().request_body_beside("put", &json, MARK, vec![vec![1]]));
    assert!(why.contains("a marker names the byte value 1"), "{why}");
    let json = format!("{{\"a\":{},\"b\":{},\"loose\":{{}}}}", mark(0), mark(0));
    let why = refused(reflect().request_body_beside("two", &json, MARK, vec![vec![1]]));
    assert!(why.contains("the byte value 0 is named twice"), "{why}");
}

#[test]
fn what_marks_the_values_is_32_upper_case_hex_digits_or_nothing_is_packed() {
    for bad in [
        "",
        "00112233445566778899aabbccddeeff",
        "00112233445566778899AABBCCDDEEF",
        "00112233445566778899AABBCCDDEEFG",
    ] {
        let why = refused(reflect().request_body_beside("none", "{}", bad, vec![]));
        assert!(why.contains("upper-case hex digits"), "{bad}: {why}");
    }
}

#[test]
fn more_than_8_mib_together_or_more_than_64_values_are_refused_in_words() {
    let json = format!("{{\"a\":{},\"b\":{},\"loose\":{{}}}}", mark(0), mark(1));
    let half = MAX_BESIDE_BYTES / 2;
    let why = refused(reflect().request_body_beside(
        "two",
        &json,
        MARK,
        vec![vec![0; half], vec![0; half + 1]],
    ));
    assert!(
        why.contains(&format!(
            "byte values of {} bytes together are more than is taken ({MAX_BESIDE_BYTES} bytes)",
            MAX_BESIDE_BYTES + 1
        )),
        "{why}"
    );
    // (Exactly the most is taken.)
    reflect()
        .request_body_beside("two", &json, MARK, vec![vec![0; half], vec![0; half]])
        .unwrap();
    let why = refused(reflect().request_body_beside(
        "none",
        "{}",
        MARK,
        vec![vec![]; MAX_BESIDE_VALUES + 1],
    ));
    assert!(
        why.contains("65 byte values are more than one call holds (64)"),
        "{why}"
    );
}

#[test]
fn a_results_byte_values_come_beside_its_json_each_at_its_marker() {
    let kept = Kept {
        name: "me".to_string(),
        image: (0..=255u8).collect(),
        thumb: Some(vec![]),
        hash: [7; 20],
    };
    let out = reflect()
        .result_json_beside("two", &psio::to_pssz(&kept))
        .unwrap();
    assert_eq!(
        out.bytes,
        vec![kept.image.clone(), vec![], kept.hash.to_vec()]
    );
    let m = &out.marker;
    assert_eq!(m.len(), 32);
    assert_eq!(
        out.json,
        format!("{{\"name\":\"me\",\"image\":\"{m}00000000\",\"thumb\":\"{m}00000001\",\"hash\":\"{m}00000002\"}}")
    );
    // No digit of a byte value is in the text.
    assert!(!out.json.contains("000102"), "{}", out.json);
}

#[test]
fn a_result_that_is_bytes_and_one_that_has_none() {
    let out = reflect()
        .result_json_beside("put", &psio::to_pssz(&vec![1u8, 2]))
        .unwrap();
    assert_eq!(out.json, format!("\"{}00000000\"", out.marker));
    assert_eq!(out.bytes, vec![vec![1u8, 2]]);
    let out = reflect()
        .result_json_beside("text", &psio::to_pssz(&"hi".to_string()))
        .unwrap();
    assert_eq!((out.json.as_str(), out.bytes.len()), ("\"hi\"", 0));
    let out = reflect().result_json_beside("none", &[]).unwrap();
    assert_eq!((out.json.as_str(), out.bytes.len()), ("null", 0));
}

#[test]
fn a_text_of_the_result_is_never_taken_for_a_marker() {
    // The plugin answers with a text that is the first marker a result would be given.
    let first = reflect()
        .result_json_beside("put", &psio::to_pssz(&vec![1u8]))
        .unwrap()
        .marker;
    let kept = Kept {
        name: format!("{first}00000000"),
        image: vec![4, 5],
        thumb: None,
        hash: [0; 20],
    };
    let out = reflect()
        .result_json_beside("two", &psio::to_pssz(&kept))
        .unwrap();
    assert_ne!(out.marker, first);
    assert!(!kept.name.contains(&out.marker));
    assert!(
        out.json.contains(&format!("\"name\":\"{}\"", kept.name)),
        "{}",
        out.json
    );
    assert!(
        out.json
            .contains(&format!("\"image\":\"{}00000000\"", out.marker)),
        "{}",
        out.json
    );
}

#[test]
fn a_result_of_more_than_8_mib_of_byte_values_is_refused_in_words() {
    let big = vec![0u8; MAX_BESIDE_BYTES + 1];
    let why = format!(
        "{:#}",
        reflect()
            .result_json_beside("put", &psio::to_pssz(&big))
            .unwrap_err()
    );
    assert!(why.contains("more than is taken (8388608 bytes)"), "{why}");
}
