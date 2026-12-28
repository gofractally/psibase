//! THE GUARD, BY CONSTRUCTION (`places`): the bytes places of what an
//! interface hands a page are found by its SCHEMA, and each is tried, so a
//! method or an event nobody wrote a test for cannot bring a byte value to
//! a page as text.
//!
//! Here: that the walk finds every bytes place of what goes out and
//! nothing else (through a record, a variant, a tuple, a list, a fixed
//! count of elements, an optional, a box, a map, a set, a type that holds
//! itself and a value packed as bytes of its own), in a method's result
//! and in an event's arguments; that none of them is left in text; and
//! that a place that cannot be tried is said, and not passed by.
//!
//! Each is asked of the schema as psio's builder writes it (every type an
//! entry of its own, named where it is used) and with the types that have
//! no name of their own written out where they are used ([`both`]).
//!
//! The same guard by sample, over values drawn many ways, is `guard.rs`.

use psibase_broker::reflect::Reflect;
use psibase_client_plugin::interface;
use psio::pssz::schema_ir::{
    AnyType, AnyValue, Attribute, Custom, Member, Nested, Object, Optional, Schema, SchemaBuilder,
    Struct, Type, Variant,
};
use psio::pssz::{BoundedList, Uint256};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::{BTreeMap, BTreeSet};

type B8 = BoundedList<u8, 8>;

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Inner {
    pub key: [u8; 32],
    pub n: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Rec {
    pub id: [u8; 4],
    pub name: String,
    pub inner: Inner,
    pub maybe: Option<Inner>,
    pub many: Vec<Inner>,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum Case {
    Text(String),
    Free(Vec<u8>),
    Rec(Inner),
}

/// A type that holds itself.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Tree {
    pub id: [u8; 4],
    pub kids: Vec<Tree>,
}

/// A variant that holds itself, by a record in its first alternative.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum Expr {
    Neg(Signed),
    Lit([u8; 4]),
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Signed {
    pub tag: [u8; 4],
    pub of: Box<Expr>,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Formula {
    pub id: [u8; 4],
    pub e: Expr,
}

/// Names for numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[repr(u8)]
pub enum Colour {
    Red = 1,
    Green = 2,
}

/// Each thing that holds no other and is no bytes, beside bytes.
#[derive(Debug, Clone, PartialEq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Painted {
    pub colour: Colour,
    pub wide: Uint256,
    pub on: bool,
    pub ratio: f32,
    pub big: f64,
    pub delta: i32,
    pub id: [u8; 4],
}

/// A record whose members' rules are the members' own (`lengthBound`), in
/// the schema of [`reflect_limited`].
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Limited {
    pub at_most: Vec<u8>,
    pub exactly: Vec<u8>,
    pub at_least: Vec<u8>,
    pub or_none: Option<Vec<u8>>,
}

/// A record whose member `held` is, in the schema of [`reflect_nested`], a
/// value packed inside the record as bytes of its own (psio's `Nested`).
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Holder {
    pub held: [u8; 4],
    pub note: String,
}

/// A record whose member `odd` is, in the schemas of [`reflect_odd`], what
/// no value can be made of.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Odd {
    pub id: [u8; 4],
    pub odd: u32,
}

interface! {
    pub trait Api = "walk" {
        // Bytes itself, of each kind.
        fn free() -> Vec<u8>;
        fn fixed() -> [u8; 4];
        fn bounded() -> B8;
        // No bytes place.
        fn none();
        fn number() -> u64;
        fn text() -> String;
        fn wide() -> Uint256;
        // A bytes place in the arguments is none of what goes out.
        fn takes(v: Vec<u8>, id: [u8; 4]) -> u32;
        // Inside each thing that holds another.
        fn maybe() -> Option<Vec<u8>>;
        fn list() -> Vec<[u8; 4]>;
        fn array() -> [B8; 2];
        fn record() -> Rec;
        fn case() -> Case;
        fn pair() -> (u32, Vec<u8>, Inner);
        fn boxed() -> Box<Inner>;
        fn by_bytes() -> BTreeMap<[u8; 4], Vec<u8>>;
        fn by_name() -> BTreeMap<String, Inner>;
        fn set() -> BTreeSet<Vec<u8>>;
        fn tree() -> Tree;
        fn formula() -> Formula;
        fn painted() -> Painted;
        fn limited() -> Limited;
        fn holder() -> Holder;
        fn odd() -> Odd;
    }
}

interface! {
    pub trait Events = "walk.events" {
        fn sent(v: Inner, raw: Vec<u8>, n: u32);
        fn quiet(n: u32, text: String);
    }
}

/// Every bytes place of what the interface hands a page, as the walk is to
/// say them: in the order of the schema.
const PLACES: &[&str] = &[
    "the result of free",
    "the result of fixed",
    "the result of bounded",
    "the result of maybe",
    "the result of list: []",
    "the result of array: []",
    "the result of record: id",
    "the result of record: inner.key",
    "the result of record: maybe.key",
    "the result of record: many[].key",
    "the result of case: Free",
    "the result of case: Rec.key",
    "the result of pair: [1]",
    "the result of pair: [2].key",
    "the result of boxed: key",
    "the result of by_bytes: [][0]",
    "the result of by_bytes: [][1]",
    "the result of by_name: [][1].key",
    "the result of set: []",
    "the result of tree: id",
    "the result of formula: id",
    "the result of formula: e.Neg.tag",
    "the result of formula: e.Lit",
    "the result of painted: id",
    "the result of limited: at_most",
    "the result of limited: exactly",
    "the result of limited: at_least",
    "the result of limited: or_none",
    "the result of holder: held",
    "the result of odd: id",
    "the event sent: v.key",
    "the event sent: raw",
    // (Nothing of `none`, `number`, `text`, `wide`, `takes` and `quiet`.)
];

fn written() -> Vec<String> {
    PLACES.iter().map(|place| place.to_string()).collect()
}

fn none() -> Vec<String> {
    Vec::new()
}

fn schema() -> Schema {
    let mut builder = SchemaBuilder::new();
    builder.insert_interface::<api::Tag>().unwrap();
    builder.insert_argument_lists::<api::Tag>().unwrap();
    builder.insert_interface::<events::Tag>().unwrap();
    builder.insert_argument_lists::<events::Tag>().unwrap();
    builder.finish()
}

fn reflect() -> Reflect {
    Reflect::of("walk", schema()).unwrap()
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

/// The same interface, with the members of [`Limited`] bounded by rules of
/// their own: a place takes none of the counts a value is made with where
/// there is no rule (no bytes off the way to it, 3 on it).
fn reflect_limited() -> Reflect {
    let rules = [
        ("at_most", "max=2"),
        ("exactly", "exact=5"),
        ("at_least", "min=30"),
        ("or_none", "min=4,max=4"),
    ];
    let mut schema = schema();
    let limited = each_member(&mut schema, |member| {
        let rule = rules.iter().find(|(name, _)| *name == member.name);
        if let Some((_, rule)) = rule {
            member.attributes.push(Attribute {
                name: "lengthBound".to_string(),
                value: Some(rule.to_string()),
            });
        }
        rule.is_some()
    });
    assert_eq!(limited, 4, "the four members of those names");
    Reflect::of("walk", schema).unwrap()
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
    Reflect::of("walk", schema).unwrap()
}

/// The same interface, with the member `odd` of [`Odd`] as `odd` makes of
/// the type it has.
fn reflect_odd(odd: impl Fn(Box<AnyType>) -> AnyValue) -> Reflect {
    let mut schema = schema();
    let changed = each_member(&mut schema, |member| {
        let it = member.name == "odd";
        if it {
            member.r#type = Box::new(AnyType::new(odd(member.r#type.clone())));
        }
        it
    });
    assert_eq!(changed, 1, "the one member of that name");
    Reflect::of("walk", schema).unwrap()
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

// ---------------------------------------------------------------------
// The walk.

#[test]
fn every_bytes_place_of_what_goes_out_is_found_and_nothing_else() {
    for (form, reflect) in both(&reflect()) {
        assert_eq!(reflect.bytes_places(), written(), "{form}the places");
    }
}

#[test]
fn a_bytes_place_in_a_value_packed_as_bytes_of_its_own_is_found() {
    for (form, reflect) in both(&reflect_nested()) {
        assert_eq!(reflect.bytes_places(), written(), "{form}the places");
    }
}

// ---------------------------------------------------------------------
// Each place tried.

#[test]
fn no_bytes_place_is_left_in_text() {
    for (form, reflect) in both(&reflect()) {
        assert_eq!(reflect.bytes_left_in_text(), none(), "{form}left in text");
    }
}

#[test]
fn a_place_is_tried_with_a_value_its_own_rule_takes() {
    for (form, reflect) in both(&reflect_limited()) {
        assert_eq!(reflect.bytes_left_in_text(), none(), "{form}left in text");
    }
}

#[test]
fn a_place_in_a_value_packed_as_bytes_of_its_own_is_tried() {
    for (form, reflect) in both(&reflect_nested()) {
        assert_eq!(reflect.bytes_left_in_text(), none(), "{form}left in text");
    }
}

#[test]
fn a_place_beside_a_value_that_is_any_json_is_tried() {
    // (The type of a text, as the schema has it: psio's `json` is one.)
    let mut text = None;
    each_member(&mut schema(), |member| {
        if member.name == "note" {
            text = Some(member.r#type.clone());
        }
        false
    });
    let text = text.unwrap();
    let json = reflect_odd(|_| {
        AnyValue::Custom(Custom {
            r#type: text.clone(),
            id: "json".to_string(),
        })
    });
    for (form, reflect) in both(&json) {
        assert_eq!(reflect.bytes_left_in_text(), none(), "{form}left in text");
    }
}

// ---------------------------------------------------------------------
// What cannot be tried is said.

#[test]
fn a_place_beside_what_no_value_is_made_of_is_said_and_not_passed_by() {
    let unknown = reflect_odd(|r#type| {
        AnyValue::Custom(Custom {
            r#type,
            id: "unknown".to_string(),
        })
    });
    for (form, reflect) in both(&unknown) {
        assert_eq!(
            reflect.bytes_left_in_text(),
            ["the result of odd: id: no value was made to try it with: a `unknown` has no JSON"],
            "{form}left in text"
        );
    }
}

#[test]
fn a_type_the_schema_does_not_have_is_a_place_that_is_said() {
    let gone = reflect_odd(|_| {
        AnyValue::Type(Type {
            r#type: "gone".to_string(),
        })
    });
    for (form, reflect) in both(&gone) {
        let why = "no value was made to try it with: pssz schema: unresolved named type";
        assert_eq!(
            reflect.bytes_left_in_text(),
            [
                format!("the result of odd: id: {why}"),
                format!("the result of odd: odd: {why}"),
            ],
            "{form}left in text"
        );
    }
}

#[test]
fn what_is_too_deep_to_walk_is_a_place_that_is_said() {
    // (An optional in an optional, and so on: deeper than the walk goes.)
    let deep = reflect_odd(|r#type| {
        let mut deep = AnyValue::Option(Optional { r#type });
        for _ in 0..70 {
            deep = AnyValue::Option(Optional {
                r#type: Box::new(AnyType::new(deep)),
            });
        }
        deep
    });
    // (And psio packs no value of a type that deep: the place beside it
    // is not tried either.)
    assert_eq!(
        deep.bytes_left_in_text(),
        [
            "the result of odd: id: the value made to try it with is not packed: pssz dynamic: depth limit exceeded",
            "the result of odd: odd: no value was made to try it with: it is deeper than 64 types",
        ]
    );
}

// ---------------------------------------------------------------------
// The interfaces of the plugin runtime: the ones that are there to load.

#[test]
fn no_bytes_place_of_the_brokers_services_is_left_in_text() {
    let mut builder = SchemaBuilder::new();
    builder
        .insert_interface::<psibase_client_plugin::host::api::Tag>()
        .unwrap();
    builder
        .insert_argument_lists::<psibase_client_plugin::host::api::Tag>()
        .unwrap();
    let host = Reflect::of("host", builder.finish()).unwrap();
    assert_eq!(host.bytes_left_in_text(), none());
}
