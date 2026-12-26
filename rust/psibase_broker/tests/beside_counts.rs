//! A call's byte values BESIDE its JSON (`reflect`), AT EVERY PLACE THE
//! SCHEMA SAYS IS BYTES: a list, a bounded list of any bound, a fixed count
//! of any count; alone, and inside an optional, a record, a variant, a
//! tuple, a list of byte values, a box and a value packed as bytes of its
//! own; in the arguments and in the result.
//!
//! The marker that stands at the place in the JSON is as long as it is (20
//! bytes) whatever the place takes. The place's own rule is judged on the
//! bytes that came beside, and a value the place does not take is refused
//! in words that say the place, its rule and the count that came.
//!
//! Each of this is asked of TWO FORMS OF THE SAME SCHEMA ([`both`]): as
//! psio's builder writes it, where every type is an entry of its own and is
//! named where it is used; and with the types that have no name of their
//! own written out where they are used, as another writer may.

use psibase_broker::reflect::Reflect;
use psibase_client_plugin::interface;
use psio::pssz::schema_ir::{
    AnyType, AnyValue, Attribute, Member, Nested, Object, Schema, SchemaBuilder, Struct, Variant,
};
use psio::pssz::{BoundedList, Uint256};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

type Short = BoundedList<u8, 8>;

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Rec {
    pub name: String,
    pub key: [u8; 32],
    pub short: Short,
    pub blob: Vec<u8>,
    pub id: Option<[u8; 36]>,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum Either {
    Key([u8; 32]),
    Short(Short),
    Blob(Vec<u8>),
    Text(String),
}

/// A record whose members' rules are the members' own (`lengthBound`), in
/// the schema of [`reflect_limited`]: a schema can say that, and these Rust
/// types cannot.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Limited {
    pub at_most: Vec<u8>,
    pub exactly: Vec<u8>,
    pub at_least: Vec<u8>,
    pub maybe: Option<Vec<u8>>,
}

/// A number of 256 bits beside a byte value: it is 32 bytes when packed,
/// and no byte value.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Wide {
    pub n: Uint256,
    pub v: [u8; 4],
    pub text: String,
}

/// A bytes place inside a box (psio's `box`), alone and inside an optional.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Boxed {
    pub boxed: Box<[u8; 4]>,
    pub or_none: Option<Box<Short>>,
}

/// A record whose member `held` is, in the schema of [`reflect_nested`], a
/// value packed inside the record as bytes of its own (psio's `Nested`).
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Holder {
    pub held: [u8; 4],
    pub note: String,
}

interface! {
    pub trait Api = "counts" {
        // A fixed count, of each count.
        fn f0(v: [u8; 0]) -> [u8; 0];
        fn f1(v: [u8; 1]) -> [u8; 1];
        fn f4(v: [u8; 4]) -> [u8; 4];
        fn f16(v: [u8; 16]) -> [u8; 16];
        fn f19(v: [u8; 19]) -> [u8; 19];
        fn f20(v: [u8; 20]) -> [u8; 20];
        fn f21(v: [u8; 21]) -> [u8; 21];
        fn f32(v: [u8; 32]) -> [u8; 32];
        fn f36(v: [u8; 36]) -> [u8; 36];
        // A bounded list, of bounds under, at and over the 20 bytes of a marker.
        fn b1(v: BoundedList<u8, 1>) -> BoundedList<u8, 1>;
        fn b8(v: BoundedList<u8, 8>) -> BoundedList<u8, 8>;
        fn b19(v: BoundedList<u8, 19>) -> BoundedList<u8, 19>;
        fn b20(v: BoundedList<u8, 20>) -> BoundedList<u8, 20>;
        fn b21(v: BoundedList<u8, 21>) -> BoundedList<u8, 21>;
        fn b64(v: BoundedList<u8, 64>) -> BoundedList<u8, 64>;
        // A list.
        fn list(v: Vec<u8>) -> Vec<u8>;
        // Inside an optional.
        fn of(v: Option<[u8; 4]>) -> Option<[u8; 4]>;
        fn ob(v: Option<Short>) -> Option<Short>;
        fn ol(v: Option<Vec<u8>>) -> Option<Vec<u8>>;
        // Inside a record, a variant, a tuple.
        fn record(v: Rec) -> Rec;
        fn variant(v: Either) -> Either;
        fn tuple(v: ([u8; 4], Short, Vec<u8>)) -> ([u8; 4], Short, Vec<u8>);
        // A list of byte values.
        fn lf(v: Vec<[u8; 4]>) -> Vec<[u8; 4]>;
        fn lb(v: Vec<Short>) -> Vec<Short>;
        fn ll(v: Vec<Vec<u8>>) -> Vec<Vec<u8>>;
        // Places of different kinds in one call.
        fn several(key: [u8; 32], short: Short, blob: Vec<u8>, name: String) -> Rec;
        fn limited(v: Limited) -> Limited;
        fn wide(v: Wide) -> Wide;
        fn boxed(v: Boxed) -> Boxed;
        fn holder(v: Holder) -> Holder;
    }
}

const MARK: &str = "00112233445566778899AABBCCDDEEFF";

fn schema() -> Schema {
    let mut builder = SchemaBuilder::new();
    builder.insert_interface::<api::Tag>().unwrap();
    builder.insert_argument_lists::<api::Tag>().unwrap();
    builder.finish()
}

fn reflect() -> Reflect {
    Reflect::of("counts", schema()).unwrap()
}

/// The same interface, with the members of [`Limited`] bounded by rules of
/// their own.
fn reflect_limited() -> Reflect {
    let rules = [
        ("at_most", "max=4"),
        ("exactly", "exact=3"),
        ("at_least", "min=30"),
        ("maybe", "max=2"),
    ];
    let mut schema = schema();
    each_member(&mut schema, |member| {
        let rule = rules.iter().find(|(name, _)| *name == member.name);
        if let Some((_, rule)) = rule {
            member.attributes.push(Attribute {
                name: "lengthBound".to_string(),
                value: Some(rule.to_string()),
            });
        }
        rule.is_some()
    });
    Reflect::of("counts", schema).unwrap()
}

/// The same interface, with the member `held` of [`Holder`] packed inside
/// its record as bytes of its own.
fn reflect_nested() -> Reflect {
    let mut schema = schema();
    let nested = each_member(&mut schema, |member| {
        let held = member.name == "held";
        if held {
            let inner = member.r#type.clone();
            member.r#type = Box::new(AnyType::new(AnyValue::Nested(Nested { r#type: inner })));
        }
        held
    });
    assert_eq!(nested, 1, "the one member of that name");
    Reflect::of("counts", schema).unwrap()
}

/// Every member of every record the schema names is handed to `change`; how
/// many of them it said it changed.
fn each_member(schema: &mut Schema, mut change: impl FnMut(&mut Member) -> bool) -> usize {
    let mut changed = 0;
    for named in schema.types.iter_mut() {
        let (AnyValue::Struct(Struct { members, .. }) | AnyValue::Object(Object { members, .. })) =
            &mut named.r#type.value
        else {
            continue;
        };
        for member in members.iter_mut() {
            changed += usize::from(change(member));
        }
    }
    changed
}

/// The same schema as another writer may write it: a type with no name of
/// its own (`@N`: psio's builder gives every type it meets an entry) is
/// written out wherever it is used, and has no entry.
fn written_out(mut schema: Schema) -> Schema {
    let unnamed: Vec<Member> = schema
        .types
        .iter()
        .filter(|entry| entry.name.starts_with('@'))
        .cloned()
        .collect();
    assert!(!unnamed.is_empty(), "the builder's schema has such types");
    schema.types.retain(|entry| !entry.name.starts_with('@'));
    for entry in schema.types.iter_mut() {
        write_out(&unnamed, &mut entry.r#type);
    }
    for interface in schema.interfaces.iter_mut() {
        interface.type_names.retain(|name| !name.starts_with('@'));
        for func in interface.funcs.iter_mut() {
            for param in func.params.iter_mut() {
                write_out(&unnamed, &mut param.r#type);
            }
            if let Some(result) = func.result.as_mut() {
                write_out(&unnamed, result);
            }
        }
    }
    schema
}

fn write_out(unnamed: &[Member], ty: &mut AnyType) {
    while let AnyValue::Type(named) = &ty.value {
        let Some(found) = unnamed.iter().find(|entry| entry.name == named.r#type) else {
            return;
        };
        *ty = (*found.r#type).clone();
    }
    match &mut ty.value {
        AnyValue::Struct(Struct { members, .. })
        | AnyValue::Object(Object { members, .. })
        | AnyValue::Variant(Variant { members, .. }) => members
            .iter_mut()
            .for_each(|member| write_out(unnamed, &mut member.r#type)),
        AnyValue::Tuple(tuple) => tuple
            .members
            .iter_mut()
            .for_each(|member| write_out(unnamed, member)),
        AnyValue::Array(inner) => write_out(unnamed, &mut inner.r#type),
        AnyValue::List(inner) => write_out(unnamed, &mut inner.r#type),
        AnyValue::BoundedList(inner) => write_out(unnamed, &mut inner.r#type),
        AnyValue::Option(inner) => write_out(unnamed, &mut inner.r#type),
        AnyValue::Custom(inner) => write_out(unnamed, &mut inner.r#type),
        AnyValue::Nested(inner) => write_out(unnamed, &mut inner.r#type),
        _ => (),
    }
}

/// `reflect`, and the same interface by its schema with its unnamed types
/// written out ([`written_out`]); with each, what a finding about it
/// begins with.
fn both(reflect: &Reflect) -> [(&'static str, Reflect); 2] {
    let written = written_out(reflect.schema.clone());
    [
        (
            "",
            Reflect::of(&reflect.service, reflect.schema.clone()).unwrap(),
        ),
        (
            "TYPES WRITTEN OUT: ",
            Reflect::of(&reflect.service, written).unwrap(),
        ),
    ]
}

/// `count` bytes, each another than the one before it.
fn bytes(count: usize) -> Vec<u8> {
    (0..count).map(|i| (i * 7 + 3) as u8).collect()
}

fn short(count: usize) -> Short {
    Short::try_from_vec(bytes(count)).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// `1 byte`, `2 bytes`.
fn n_bytes(count: usize) -> String {
    match count {
        1 => "1 byte".to_string(),
        count => format!("{count} bytes"),
    }
}

/// `shape` with each `#n` replaced by `at(n)`, for the first `values` of them.
fn filled(shape: &str, values: usize, at: impl Fn(usize) -> String) -> String {
    (0..values).rev().fold(shape.to_string(), |text, n| {
        text.replace(&format!("#{n}"), &at(n))
    })
}

/// `shape` with the marker of the byte value `n` where it has `#n`.
fn marked(shape: &str, marker: &str, values: usize) -> String {
    filled(shape, values, |n| format!("\"{marker}{n:08X}\""))
}

/// WHAT IS NOT AS IT SHOULD BE (nothing: all is) with `method(v)`, which
/// answers a value of `v`'s own type. Called with `v` as the JSON `shape`,
/// in which `#0`, `#1`, ... stand where the byte values `values` are, the
/// call is packed as `typed` is; and answering `typed`, its JSON is `shape`
/// with a marker at each of those places, and its byte values are `values`.
/// (By both forms of the schema.)
fn amiss<T: psio::pssz::PsszPack<psio::Pssz> + Clone>(
    reflect: &Reflect,
    method: &str,
    shape: &str,
    values: &[Vec<u8>],
    typed: &T,
) -> Vec<String> {
    let mut amiss = Vec::new();
    let counts: Vec<usize> = values.iter().map(Vec::len).collect();
    let json = format!("{{\"v\":{}}}", marked(shape, MARK, values.len()));
    for (form, reflect) in both(reflect) {
        match reflect.request_body_beside(method, &json, MARK, values.to_vec()) {
            Ok(body) if body == psio::to_pssz(&(typed.clone(),)) => (),
            Ok(body) => amiss.push(format!(
                "{form}{method} called with values of {counts:?} bytes: packed as {}",
                hex(&body)
            )),
            Err(why) => amiss.push(format!(
                "{form}{method} called with values of {counts:?} bytes: {why:#}"
            )),
        }
        match reflect.result_json_beside(method, &psio::to_pssz(typed)) {
            Ok(out)
                if out.json == marked(shape, &out.marker, values.len()) && out.bytes == values => {}
            Ok(out) => amiss.push(format!(
                "{form}{method} answering values of {counts:?} bytes: {} with {} values beside",
                out.json,
                out.bytes.len()
            )),
            Err(why) => amiss.push(format!(
                "{form}{method} answering values of {counts:?} bytes: {why:#}"
            )),
        }
    }
    amiss
}

/// WHAT IS NOT AS IT SHOULD BE (nothing: all is) with `method(v)`, where
/// the schema says what no Rust type here does: called with `values` beside
/// its JSON, it is packed as the same bytes written as hex text are; and
/// answering them, its JSON is `shape` with a marker at each of their
/// places, and its byte values are `values`. (By both forms of the schema.)
fn amiss_as_hex(reflect: &Reflect, method: &str, shape: &str, values: &[Vec<u8>]) -> Vec<String> {
    let mut amiss = Vec::new();
    let as_hex = filled(shape, values.len(), |n| format!("\"{}\"", hex(&values[n])));
    let json = format!("{{\"v\":{}}}", marked(shape, MARK, values.len()));
    for (form, reflect) in both(reflect) {
        let plain = reflect
            .request_body(method, &format!("{{\"v\":{as_hex}}}"))
            .unwrap();
        match reflect.request_body_beside(method, &json, MARK, values.to_vec()) {
            Ok(body) if body == plain => (),
            Ok(body) => amiss.push(format!("{form}{method} called: packed as {}", hex(&body))),
            Err(why) => amiss.push(format!("{form}{method} called: {why:#}")),
        }
        let answered = reflect.result_body(method, &as_hex).unwrap();
        match reflect.result_json_beside(method, &answered) {
            Ok(out)
                if out.json == marked(shape, &out.marker, values.len()) && out.bytes == values => {}
            Ok(out) => amiss.push(format!(
                "{form}{method} answering: {} with {} values beside",
                out.json,
                out.bytes.len()
            )),
            Err(why) => amiss.push(format!("{form}{method} answering: {why:#}")),
        }
    }
    amiss
}

/// Why `method(v)` is refused, called with `v` as the JSON `shape` and
/// `values` beside it.
fn refused(reflect: &Reflect, method: &str, shape: &str, values: Vec<Vec<u8>>) -> String {
    let json = format!("{{\"v\":{}}}", marked(shape, MARK, values.len()));
    match reflect.request_body_beside(method, &json, MARK, values) {
        Ok(body) => format!("NOT REFUSED: packed as {}", hex(&body)),
        Err(why) => format!("{why:#}"),
    }
}

/// What of `cases` (a method, the JSON shape of its `v`, the counts of the
/// byte values beside it, and what the refusal says) is not refused in
/// those words. (By both forms of the schema.)
fn not_said(reflect: &Reflect, cases: &[(&str, &str, &[usize], &str)]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (form, reflect) in both(reflect) {
        for (method, shape, counts, said) in cases {
            let values = counts.iter().map(|count| bytes(*count)).collect();
            let why = refused(&reflect, method, shape, values);
            if !why.contains(said) {
                wrong.push(format!(
                    "{form}{method} with values of {counts:?} bytes: {why}"
                ));
            }
        }
    }
    wrong
}

const NOTHING: Vec<String> = Vec::new();

/// A FIXED COUNT, OF ANY COUNT: a value of that count passes, into the
/// call and out of the result. (Among them 20, as many bytes as a marker
/// is, and counts under and over it.)
#[test]
fn a_byte_value_beside_passes_at_a_fixed_count_of_any_count() {
    let reflect = reflect();
    let mut wrong = Vec::new();
    macro_rules! fixed {
        ($($method:literal: $count:literal),*) => {$(
            let typed: [u8; $count] = bytes($count).try_into().unwrap();
            wrong.extend(amiss(&reflect, $method, "#0", &[bytes($count)], &typed));
        )*};
    }
    fixed!("f0": 0, "f1": 1, "f4": 4, "f16": 16, "f19": 19, "f20": 20, "f21": 21, "f32": 32, "f36": 36);
    assert_eq!(wrong, NOTHING);
}

/// A BOUNDED LIST, OF ANY BOUND (under, at and over the 20 bytes of a
/// marker): a value of no bytes, of one, of as many as the bound, and of 20
/// where the bound takes them, passes both ways.
#[test]
fn a_byte_value_beside_passes_at_a_bounded_list_of_any_bound() {
    let reflect = reflect();
    let mut wrong = Vec::new();
    macro_rules! bounded {
        ($($method:literal: $bound:literal),*) => {$(
            for count in [0usize, 1, $bound, 20] {
                if count <= $bound {
                    let typed = BoundedList::<u8, $bound>::try_from_vec(bytes(count)).unwrap();
                    wrong.extend(amiss(&reflect, $method, "#0", &[bytes(count)], &typed));
                }
            }
        )*};
    }
    bounded!("b1": 1, "b8": 8, "b19": 19, "b20": 20, "b21": 21, "b64": 64);
    assert_eq!(wrong, NOTHING);
}

/// A LIST: a value of any count passes both ways.
#[test]
fn a_byte_value_beside_passes_at_a_list_whatever_its_count() {
    let reflect = reflect();
    let mut wrong = Vec::new();
    for count in [0usize, 1, 19, 20, 21, 36, 4096] {
        wrong.extend(amiss(
            &reflect,
            "list",
            "#0",
            &[bytes(count)],
            &bytes(count),
        ));
    }
    assert_eq!(wrong, NOTHING);
}

/// A VALUE THAT IS ITSELF 20 BYTES is the value it is, at each kind of
/// place: also one whose bytes are what a marker of this very call would
/// be (it would name the value 1).
#[test]
fn a_value_of_20_bytes_is_the_value_it_is_also_where_it_reads_as_a_marker_would() {
    let reflect = reflect();
    let mut like_a_marker: Vec<u8> = (0..16)
        .map(|i| u8::from_str_radix(&MARK[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    like_a_marker.extend([0, 0, 0, 1]);
    let mut wrong = Vec::new();
    for value in [bytes(20), like_a_marker.clone()] {
        let fixed: [u8; 20] = value.clone().try_into().unwrap();
        let bounded = BoundedList::<u8, 20>::try_from_vec(value.clone()).unwrap();
        let roomy = BoundedList::<u8, 64>::try_from_vec(value.clone()).unwrap();
        let values = [value.clone()];
        wrong.extend(amiss(&reflect, "f20", "#0", &values, &fixed));
        wrong.extend(amiss(&reflect, "b20", "#0", &values, &bounded));
        wrong.extend(amiss(&reflect, "b64", "#0", &values, &roomy));
        wrong.extend(amiss(&reflect, "list", "#0", &values, &value));
    }
    // (And before the value it would name: each marker is read once.)
    let two = vec![like_a_marker, vec![9u8]];
    wrong.extend(amiss(&reflect, "ll", "[#0,#1]", &two, &two));
    assert_eq!(wrong, NOTHING);
}

/// A VALUE OF ANOTHER COUNT THAN A FIXED PLACE TAKES IS REFUSED, in words
/// that say the place, the count it takes and the count that came: fewer,
/// more, none, and the 20 of a marker.
#[test]
fn a_value_of_another_count_than_a_fixed_place_takes_is_refused_in_words_that_say_both() {
    let cases: Vec<(&str, usize, usize)> = vec![
        ("f4", 4, 3),
        ("f4", 4, 5),
        ("f4", 4, 0),
        ("f4", 4, 20),
        ("f0", 0, 1),
        ("f1", 1, 2),
        ("f1", 1, 0),
        ("f16", 16, 20),
        ("f19", 19, 20),
        ("f20", 20, 2),
        ("f20", 20, 19),
        ("f20", 20, 21),
        ("f21", 21, 20),
        ("f32", 32, 36),
        ("f36", 36, 32),
    ];
    let reflect = reflect();
    let mut wrong = Vec::new();
    for (method, takes, came) in cases {
        let said = format!(
            "`v` takes exactly {}, and {} came",
            n_bytes(takes),
            n_bytes(came)
        );
        wrong.extend(not_said(&reflect, &[(method, "#0", &[came], &said)]));
    }
    assert_eq!(wrong, NOTHING);
}

/// A VALUE OVER THE BOUND OF A BOUNDED LIST IS REFUSED, in words that say
/// the place, its bound and the count that came.
#[test]
fn a_value_over_the_bound_of_a_bounded_list_is_refused_in_words_that_say_both() {
    let cases: Vec<(&str, usize, usize)> = vec![
        ("b1", 1, 2),
        ("b8", 8, 9),
        ("b8", 8, 20),
        ("b19", 19, 20),
        ("b20", 20, 21),
        ("b21", 21, 22),
        ("b64", 64, 65),
    ];
    let reflect = reflect();
    let mut wrong = Vec::new();
    for (method, bound, came) in cases {
        let said = format!(
            "`v` takes at most {}, and {} came",
            n_bytes(bound),
            n_bytes(came)
        );
        wrong.extend(not_said(&reflect, &[(method, "#0", &[came], &said)]));
    }
    assert_eq!(wrong, NOTHING);
}

/// BYTES WRITTEN AS HEX TEXT IN THE JSON OF SUCH A CALL are judged as the
/// values beside are: read as before where they fit, and refused in the
/// same words where they do not.
#[test]
fn hex_text_in_the_json_of_such_a_call_is_judged_by_the_same_rule_in_the_same_words() {
    let reflect = reflect();
    let fits = "{\"v\":\"0A0B0C0D\"}";
    assert_eq!(
        reflect
            .request_body_beside("f4", fits, MARK, vec![])
            .map_err(|why| format!("{why:#}")),
        Ok(psio::to_pssz(&([10u8, 11, 12, 13],)))
    );
    // (Beside a value that came beside, too.)
    let json = format!(
        "{{\"key\":\"{}\",\"short\":{},\"blob\":\"\",\"name\":\"n\"}}",
        hex(&bytes(32)),
        marked("#0", MARK, 1)
    );
    let key: [u8; 32] = bytes(32).try_into().unwrap();
    assert_eq!(
        reflect
            .request_body_beside("several", &json, MARK, vec![bytes(8)])
            .map_err(|why| format!("{why:#}")),
        Ok(psio::to_pssz(&(
            key,
            short(8),
            Vec::<u8>::new(),
            "n".to_string()
        )))
    );
    let wrong = not_said(
        &reflect,
        &[
            (
                "f4",
                "\"0A0B\"",
                &[],
                "`v` takes exactly 4 bytes, and 2 bytes came",
            ),
            (
                "b8",
                "\"000102030405060708\"",
                &[],
                "`v` takes at most 8 bytes, and 9 bytes came",
            ),
        ],
    );
    assert_eq!(wrong, NOTHING);
}

/// INSIDE AN OPTIONAL, A RECORD, A VARIANT, A TUPLE AND A LIST OF BYTE
/// VALUES, a byte value passes at each kind of place, both ways.
#[test]
fn a_byte_value_beside_passes_inside_an_optional_a_record_a_variant_a_tuple_and_a_list() {
    let reflect = reflect();
    let fixed: [u8; 4] = bytes(4).try_into().unwrap();
    let key: [u8; 32] = bytes(32).try_into().unwrap();
    let id: [u8; 36] = bytes(36).try_into().unwrap();
    let mut wrong = Vec::new();
    // An optional: with a value, and with none.
    wrong.extend(amiss(&reflect, "of", "#0", &[bytes(4)], &Some(fixed)));
    wrong.extend(amiss(&reflect, "ob", "#0", &[bytes(8)], &Some(short(8))));
    wrong.extend(amiss(&reflect, "ol", "#0", &[bytes(21)], &Some(bytes(21))));
    wrong.extend(amiss(&reflect, "of", "null", &[], &None::<[u8; 4]>));
    wrong.extend(amiss(&reflect, "ob", "null", &[], &None::<Short>));
    wrong.extend(amiss(&reflect, "ol", "null", &[], &None::<Vec<u8>>));
    // A record: a fixed count, a bounded list, a list, and a fixed count inside an optional.
    let record = Rec {
        name: "n".to_string(),
        key,
        short: short(5),
        blob: bytes(300),
        id: Some(id),
    };
    wrong.extend(amiss(
        &reflect,
        "record",
        "{\"name\":\"n\",\"key\":#0,\"short\":#1,\"blob\":#2,\"id\":#3}",
        &[bytes(32), bytes(5), bytes(300), bytes(36)],
        &record,
    ));
    // A variant: each alternative that is bytes.
    wrong.extend(amiss(
        &reflect,
        "variant",
        "{\"Key\":#0}",
        &[bytes(32)],
        &Either::Key(key),
    ));
    wrong.extend(amiss(
        &reflect,
        "variant",
        "{\"Short\":#0}",
        &[bytes(8)],
        &Either::Short(short(8)),
    ));
    wrong.extend(amiss(
        &reflect,
        "variant",
        "{\"Blob\":#0}",
        &[bytes(20)],
        &Either::Blob(bytes(20)),
    ));
    // A tuple.
    wrong.extend(amiss(
        &reflect,
        "tuple",
        "[#0,#1,#2]",
        &[bytes(4), bytes(8), bytes(0)],
        &(fixed, short(8), bytes(0)),
    ));
    // A box around a bytes place, alone and inside an optional.
    let boxed = Boxed {
        boxed: Box::new(fixed),
        or_none: Some(Box::new(short(8))),
    };
    wrong.extend(amiss(
        &reflect,
        "boxed",
        "{\"boxed\":#0,\"or_none\":#1}",
        &[bytes(4), bytes(8)],
        &boxed,
    ));
    // A list of byte values: none, one, three.
    wrong.extend(amiss(&reflect, "lf", "[]", &[], &Vec::<[u8; 4]>::new()));
    wrong.extend(amiss(&reflect, "lf", "[#0]", &[bytes(4)], &vec![fixed]));
    wrong.extend(amiss(
        &reflect,
        "lf",
        "[#0,#1,#2]",
        &[bytes(4), bytes(4), bytes(4)],
        &vec![fixed; 3],
    ));
    wrong.extend(amiss(
        &reflect,
        "lb",
        "[#0,#1,#2]",
        &[bytes(8), bytes(0), bytes(3)],
        &vec![short(8), short(0), short(3)],
    ));
    wrong.extend(amiss(
        &reflect,
        "ll",
        "[#0,#1,#2]",
        &[bytes(0), bytes(20), bytes(40)],
        &vec![bytes(0), bytes(20), bytes(40)],
    ));
    assert_eq!(wrong, NOTHING);
}

/// INSIDE THEM, TOO, A VALUE ITS PLACE DOES NOT TAKE IS REFUSED, and the
/// words say which place it is: the member, the alternative, the element.
#[test]
fn a_value_its_place_does_not_take_is_refused_inside_them_too_and_the_words_say_the_place() {
    let record = "{\"name\":\"n\",\"key\":#0,\"short\":#1,\"blob\":#2,\"id\":#3}";
    let wrong = not_said(
        &reflect(),
        &[
            (
                "of",
                "#0",
                &[5],
                "`v` takes exactly 4 bytes, and 5 bytes came",
            ),
            (
                "ob",
                "#0",
                &[9],
                "`v` takes at most 8 bytes, and 9 bytes came",
            ),
            (
                "record",
                record,
                &[31, 5, 300, 36],
                "`v.key` takes exactly 32 bytes, and 31 bytes came",
            ),
            (
                "record",
                record,
                &[32, 9, 300, 36],
                "`v.short` takes at most 8 bytes, and 9 bytes came",
            ),
            (
                "record",
                record,
                &[32, 5, 300, 20],
                "`v.id` takes exactly 36 bytes, and 20 bytes came",
            ),
            (
                "variant",
                "{\"Key\":#0}",
                &[20],
                "`v.Key` takes exactly 32 bytes, and 20 bytes came",
            ),
            (
                "variant",
                "{\"Short\":#0}",
                &[9],
                "`v.Short` takes at most 8 bytes, and 9 bytes came",
            ),
            (
                "tuple",
                "[#0,#1,#2]",
                &[5, 8, 0],
                "`v[0]` takes exactly 4 bytes, and 5 bytes came",
            ),
            (
                "tuple",
                "[#0,#1,#2]",
                &[4, 9, 0],
                "`v[1]` takes at most 8 bytes, and 9 bytes came",
            ),
            (
                "lf",
                "[#0,#1]",
                &[4, 3],
                "`v[1]` takes exactly 4 bytes, and 3 bytes came",
            ),
            (
                "lb",
                "[#0,#1,#2]",
                &[8, 0, 9],
                "`v[2]` takes at most 8 bytes, and 9 bytes came",
            ),
            (
                "boxed",
                "{\"boxed\":#0,\"or_none\":#1}",
                &[5, 8],
                "`v.boxed` takes exactly 4 bytes, and 5 bytes came",
            ),
            (
                "boxed",
                "{\"boxed\":#0,\"or_none\":#1}",
                &[4, 9],
                "`v.or_none` takes at most 8 bytes, and 9 bytes came",
            ),
        ],
    );
    assert_eq!(wrong, NOTHING);
}

/// SEVERAL VALUES IN ONE CALL, AT PLACES OF DIFFERENT KINDS (a fixed
/// count, a bounded list, a list), each to the place of its own marker,
/// whatever order they came in; the first of them its place does not take
/// is the one the refusal names. AND A RESULT WITH SEVERAL: each beside
/// the JSON, at its marker.
#[test]
fn several_values_in_one_call_at_places_of_different_kinds_and_a_result_with_several() {
    let reflect = reflect();
    let key: [u8; 32] = bytes(32).try_into().unwrap();
    let json = format!(
        "{{\"key\":{},\"short\":{},\"blob\":{},\"name\":\"n\"}}",
        marked("#2", MARK, 3),
        marked("#0", MARK, 3),
        marked("#1", MARK, 3)
    );
    let call = |values: Vec<Vec<u8>>| {
        reflect
            .request_body_beside("several", &json, MARK, values)
            .map_err(|why| format!("{why:#}"))
    };
    assert_eq!(
        call(vec![bytes(8), bytes(300), bytes(32)]),
        Ok(psio::to_pssz(&(key, short(8), bytes(300), "n".to_string())))
    );
    let why = call(vec![bytes(9), bytes(300), bytes(31)]).unwrap_err();
    assert!(
        why.contains("`key` takes exactly 32 bytes, and 31 bytes came"),
        "{why}"
    );
    let why = call(vec![bytes(9), bytes(300), bytes(32)]).unwrap_err();
    assert!(
        why.contains("`short` takes at most 8 bytes, and 9 bytes came"),
        "{why}"
    );
    // The result: four byte values, of four kinds of place.
    let id: [u8; 36] = bytes(36).try_into().unwrap();
    let answered = Rec {
        name: "n".to_string(),
        key,
        short: short(1),
        blob: bytes(20),
        id: Some(id),
    };
    let out = reflect
        .result_json_beside("several", &psio::to_pssz(&answered))
        .map(|out| {
            let m = &out.marker;
            let json = format!("{{\"name\":\"n\",\"key\":\"{m}00000000\",\"short\":\"{m}00000001\",\"blob\":\"{m}00000002\",\"id\":\"{m}00000003\"}}");
            (out.json == json, out.bytes)
        })
        .map_err(|why| format!("{why:#}"));
    assert_eq!(
        out,
        Ok((true, vec![bytes(32), bytes(1), bytes(20), bytes(36)]))
    );
}

/// A MEMBER'S OWN RULE (`lengthBound`: at most, exactly, at least) IS
/// JUDGED ON THE BYTES THAT CAME, AND NOT ON THE MARKER: values that fit
/// pass both ways, packed as the same bytes written as hex text are; one
/// that does not fit is refused in words that say the rule and the count.
#[test]
fn a_members_own_rule_is_judged_on_the_bytes_that_came_and_not_on_the_marker() {
    let reflect = reflect_limited();
    let shape = "{\"at_most\":#0,\"exactly\":#1,\"at_least\":#2,\"maybe\":#3}";
    let values = [bytes(4), bytes(3), bytes(30), bytes(2)];
    assert_eq!(amiss_as_hex(&reflect, "limited", shape, &values), NOTHING);
    let wrong = not_said(
        &reflect,
        &[
            (
                "limited",
                shape,
                &[5, 3, 30, 2],
                "`v.at_most` takes at most 4 bytes, and 5 bytes came",
            ),
            (
                "limited",
                shape,
                &[4, 4, 30, 2],
                "`v.exactly` takes exactly 3 bytes, and 4 bytes came",
            ),
            (
                "limited",
                shape,
                &[4, 3, 20, 2],
                "`v.at_least` takes at least 30 bytes, and 20 bytes came",
            ),
            (
                "limited",
                shape,
                &[4, 3, 30, 3],
                "`v.maybe` takes at most 2 bytes, and 3 bytes came",
            ),
        ],
    );
    assert_eq!(wrong, NOTHING);
}

/// INSIDE A VALUE THAT IS PACKED AS BYTES OF ITS OWN (psio's `Nested`), a
/// bytes place takes its marker as any other does, and its rule is judged
/// on the bytes that came, in the same words.
#[test]
fn a_bytes_place_inside_a_value_packed_as_bytes_of_its_own_is_a_bytes_place_like_any_other() {
    let reflect = reflect_nested();
    let shape = "{\"held\":#0,\"note\":\"n\"}";
    assert_eq!(
        amiss_as_hex(&reflect, "holder", shape, &[bytes(4)]),
        NOTHING
    );
    let wrong = not_said(
        &reflect,
        &[(
            "holder",
            shape,
            &[5],
            "`v.held` takes exactly 4 bytes, and 5 bytes came",
        )],
    );
    assert_eq!(wrong, NOTHING);
}

/// A NUMBER OF 256 BITS IS NO BYTE VALUE, though it is 32 bytes when
/// packed: beside a byte value, it stays in the JSON as the number it is,
/// both ways.
#[test]
fn a_number_of_256_bits_beside_a_byte_value_stays_in_the_json() {
    let reflect = reflect();
    let wide = Wide {
        n: Uint256 { limb: [5, 0, 1, 0] },
        v: [1, 2, 3, 4],
        text: "t".to_string(),
    };
    let packed = psio::to_pssz(&wide);
    // (What the plain form writes: the number as it is, the byte value as hex.)
    let plain = reflect.result_json("wide", &packed).unwrap();
    let out = reflect
        .result_json_beside("wide", &packed)
        .map(|out| {
            let marker = format!("\"v\":\"{}00000000\"", out.marker);
            (
                out.json == plain.replace("\"v\":\"01020304\"", &marker),
                out.bytes,
            )
        })
        .map_err(|why| format!("{why:#}"));
    assert_eq!(out, Ok((true, vec![vec![1u8, 2, 3, 4]])));
    let json = format!(
        "{{\"v\":{}}}",
        plain.replace("\"01020304\"", &marked("#0", MARK, 1))
    );
    assert_eq!(
        reflect
            .request_body_beside("wide", &json, MARK, vec![vec![1, 2, 3, 4]])
            .map_err(|why| format!("{why:#}")),
        Ok(psio::to_pssz(&(wide,)))
    );
}
