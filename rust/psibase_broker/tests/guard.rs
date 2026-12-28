//! THE GUARD, BY SAMPLE: no byte value of a result or of an event reaches a
//! page as text when the page takes byte values in kind (`reflect`, BYTE
//! VALUES BESIDE THE JSON and EVENTS IN KIND).
//!
//! Over an interface with a bytes place of every kind (any count; exactly
//! 4, 16, 20 and 32; at most 8 and 64) at every depth (alone; in an
//! optional; in a list; in a record, and a record in a record; in an
//! alternative of a variant; in a tuple, a box, a map, a set and a type
//! that holds itself), with values drawn many ways (none, one byte, the
//! bytes and the digits of a marker, a value drawn before; beside texts
//! that hold a marker's digits, or read as a byte value's hex), of what is
//! handed over for each value drawn:
//!
//! - the byte values beside the JSON are the byte values of the value: as
//!   many, and the same ones;
//! - each is named in the JSON by its marker;
//! - the JSON with each value back at its marker packs to the bytes the
//!   plugin answered.
//!
//! WHICH values are the byte values of a value is said HERE, by the Rust
//! types ([`Sample::held`]), and not by the schema: the schema's reading is
//! what is judged.
//!
//! The same guard by construction, over the schema of any interface, is
//! `places.rs`.

use psibase_broker::reflect::{Beside, Reflect};
use psibase_client_plugin::interface;
use psio::pssz::schema_ir::SchemaBuilder;
use psio::pssz::{BoundedList, Pssz};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::{BTreeMap, BTreeSet};

type B8 = BoundedList<u8, 8>;
type B64 = BoundedList<u8, 64>;

/// A bytes place of each kind, beside a text and a number.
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

/// A bytes place of each kind in an alternative of its own, and what holds
/// such places in one.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum Case {
    Text(String),
    Free(Vec<u8>),
    F4([u8; 4]),
    F16([u8; 16]),
    F20([u8; 20]),
    F32([u8; 32]),
    B8(B8),
    B64(B64),
    Maybe(Option<Vec<u8>>),
    Many(Vec<[u8; 20]>),
    Record(Kinds),
}

/// A bytes place of each kind in an optional and in a list; the records
/// and the variant in a record, in an optional and in a list.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Deep {
    pub maybe: Option<Vec<u8>>,
    pub maybe_f4: Option<[u8; 4]>,
    pub maybe_f16: Option<[u8; 16]>,
    pub maybe_f20: Option<[u8; 20]>,
    pub maybe_f32: Option<[u8; 32]>,
    pub maybe_b8: Option<B8>,
    pub maybe_b64: Option<B64>,
    pub list: Vec<Vec<u8>>,
    pub list_f4: Vec<[u8; 4]>,
    pub list_f16: Vec<[u8; 16]>,
    pub list_f20: Vec<[u8; 20]>,
    pub list_f32: Vec<[u8; 32]>,
    pub list_b8: Vec<B8>,
    pub list_b64: Vec<B64>,
    pub maybe_list: Option<Vec<Option<Vec<u8>>>>,
    pub inner: Kinds,
    pub maybe_inner: Option<Kinds>,
    pub inners: Vec<Kinds>,
    pub case: Case,
    pub maybe_case: Option<Case>,
    pub cases: Vec<Case>,
}

/// A type that holds itself.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Tree {
    pub id: [u8; 4],
    pub blob: Vec<u8>,
    pub kids: Vec<Tree>,
}

/// All of it, and the places in a tuple, a box, a map (by bytes, and by a
/// text), a set and a type that holds itself.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Top {
    pub deep: Deep,
    pub maybe_deep: Option<Deep>,
    pub pair: (Vec<u8>, String, [u8; 4]),
    pub boxed: Box<Kinds>,
    pub by_bytes: BTreeMap<Vec<u8>, [u8; 4]>,
    pub by_name: BTreeMap<String, Vec<u8>>,
    pub set: BTreeSet<[u8; 16]>,
    pub tree: Tree,
    pub text: String,
}

interface! {
    pub trait Api = "guard" {
        fn top() -> Top;
        fn deep() -> Deep;
        fn kinds() -> Kinds;
        fn case() -> Case;
        fn free() -> Vec<u8>;
        fn fixed() -> [u8; 20];
        fn bounded() -> B8;
        fn maybe() -> Option<[u8; 16]>;
        fn list() -> Vec<Option<B64>>;
        fn pair() -> (Vec<u8>, String, [u8; 4]);
    }
}

interface! {
    pub trait Events = "guard.events" {
        fn top(v: Top, n: u32);
        fn cases(a: Case, b: Case, text: String);
        fn loose(free: Vec<u8>, fixed: [u8; 32], bounded: B8, maybe: Option<Vec<u8>>, list: Vec<[u8; 4]>);
    }
}

fn reflect() -> Reflect {
    let mut builder = SchemaBuilder::new();
    builder.insert_interface::<api::Tag>().unwrap();
    builder.insert_argument_lists::<api::Tag>().unwrap();
    builder.insert_interface::<events::Tag>().unwrap();
    builder.insert_argument_lists::<events::Tag>().unwrap();
    Reflect::of("guard", builder.finish()).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

// ---------------------------------------------------------------------
// Values drawn many ways.

/// What values are drawn from: the same ones at every run.
struct Draws {
    state: u64,
    /// The digits a marker begins with.
    digits: String,
    /// The byte values drawn so far.
    drawn: Vec<Vec<u8>>,
    /// How many lists the value being drawn is inside of.
    depth: usize,
}

impl Draws {
    fn of(seed: u64, digits: &str) -> Draws {
        Draws {
            state: seed,
            digits: digits.to_string(),
            drawn: Vec::new(),
            depth: 0,
        }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// The digits of a marker: of the first choice, or of one after it.
    fn marker(&mut self) -> String {
        let choice = self.below(3);
        format!("{}{choice:08X}", &self.digits[..24])
    }

    /// A byte value of any count.
    fn bytes(&mut self) -> Vec<u8> {
        let value = match self.below(10) {
            0 => Vec::new(),
            1 => vec![self.next() as u8],
            // The 20 bytes a marker is, and the 16 it begins with.
            2 => (0..20).map(|i| self.marker_byte(i)).collect(),
            3 => (0..16).map(|i| self.marker_byte(i)).collect(),
            // A marker as it stands in the JSON: its digits.
            4 => format!("{}00000000", self.marker()).into_bytes(),
            // One drawn before.
            5 | 6 if !self.drawn.is_empty() => {
                let which = self.below(self.drawn.len());
                self.drawn[which].clone()
            }
            _ => {
                let count = self.below(40);
                (0..count).map(|_| self.next() as u8).collect()
            }
        };
        self.drawn.push(value.clone());
        value
    }

    /// The byte `i` of the first marker (after its 16 bytes: of the number 0).
    fn marker_byte(&self, i: usize) -> u8 {
        match self.digits.get(2 * i..2 * i + 2) {
            Some(digits) => u8::from_str_radix(digits, 16).unwrap(),
            None => 0,
        }
    }

    fn text(&mut self) -> String {
        match self.below(8) {
            0 => String::new(),
            // What a marker begins with: the next one is then chosen.
            1 => self.marker(),
            // A marker as it stands in the JSON for the first value.
            2 => format!("{}00000000", self.marker()),
            // What reads as a byte value's hex.
            3 => {
                let value = self.bytes();
                hex(&value)
            }
            4 => "a \"quoted\" \\ text".to_string(),
            _ => format!("text {}", self.below(1000)),
        }
    }
}

/// A type values are drawn of, and the byte values a value of it holds.
trait Sample: Sized {
    fn draw(from: &mut Draws) -> Self;
    fn held(&self, values: &mut Vec<Vec<u8>>);
}

impl Sample for Vec<u8> {
    fn draw(from: &mut Draws) -> Self {
        from.bytes()
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        values.push(self.clone());
    }
}

/// (Of the ways a value of any count is drawn, cut or filled to `N`.)
impl<const N: usize> Sample for [u8; N] {
    fn draw(from: &mut Draws) -> Self {
        let mut value = from.bytes();
        value.resize(N, 0);
        value.try_into().unwrap()
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        values.push(self.to_vec());
    }
}

impl<const N: usize> Sample for BoundedList<u8, N> {
    fn draw(from: &mut Draws) -> Self {
        let mut value = from.bytes();
        value.truncate(N);
        BoundedList::try_from_vec(value).unwrap()
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        values.push(self.0.clone());
    }
}

impl Sample for String {
    fn draw(from: &mut Draws) -> Self {
        from.text()
    }
    fn held(&self, _: &mut Vec<Vec<u8>>) {}
}

impl Sample for u32 {
    fn draw(from: &mut Draws) -> Self {
        from.next() as u32
    }
    fn held(&self, _: &mut Vec<Vec<u8>>) {}
}

impl Sample for u64 {
    fn draw(from: &mut Draws) -> Self {
        from.next()
    }
    fn held(&self, _: &mut Vec<Vec<u8>>) {}
}

impl<T: Sample> Sample for Option<T> {
    fn draw(from: &mut Draws) -> Self {
        (from.below(3) > 0).then(|| T::draw(from))
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        if let Some(value) = self {
            value.held(values);
        }
    }
}

impl<T: Sample> Sample for Box<T> {
    fn draw(from: &mut Draws) -> Self {
        Box::new(T::draw(from))
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        (**self).held(values);
    }
}

/// How many of a list, a map or a set are drawn: fewer the deeper it is.
fn some(from: &mut Draws) -> usize {
    match from.depth {
        0 | 1 => from.below(4),
        2 => from.below(2),
        _ => 0,
    }
}

fn several<T: Sample>(from: &mut Draws) -> Vec<T> {
    let count = some(from);
    from.depth += 1;
    let drawn = (0..count).map(|_| T::draw(from)).collect();
    from.depth -= 1;
    drawn
}

impl<T: Sample> Sample for Vec<T> {
    fn draw(from: &mut Draws) -> Self {
        several(from)
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        self.iter().for_each(|value| value.held(values));
    }
}

impl<K: Sample + Ord, V: Sample> Sample for BTreeMap<K, V> {
    fn draw(from: &mut Draws) -> Self {
        several::<(K, V)>(from).into_iter().collect()
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        for (key, value) in self {
            key.held(values);
            value.held(values);
        }
    }
}

impl<K: Sample + Ord> Sample for BTreeSet<K> {
    fn draw(from: &mut Draws) -> Self {
        several::<K>(from).into_iter().collect()
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        self.iter().for_each(|value| value.held(values));
    }
}

macro_rules! tuple {
    ($($item:ident $n:tt),*) => {
        impl<$($item: Sample),*> Sample for ($($item,)*) {
            fn draw(from: &mut Draws) -> Self {
                ($($item::draw(from),)*)
            }
            fn held(&self, values: &mut Vec<Vec<u8>>) {
                $(self.$n.held(values);)*
            }
        }
    };
}
tuple!(A 0, B 1);
tuple!(A 0, B 1, C 2);
tuple!(A 0, B 1, C 2, D 3, E 4);

/// A record: every member drawn, and the byte values of every member.
macro_rules! record {
    ($name:ident { $($member:ident),* }) => {
        impl Sample for $name {
            fn draw(from: &mut Draws) -> Self {
                $name { $($member: Sample::draw(from)),* }
            }
            fn held(&self, values: &mut Vec<Vec<u8>>) {
                $(self.$member.held(values);)*
            }
        }
    };
}
record!(Kinds {
    free,
    f4,
    f16,
    f20,
    f32,
    b8,
    b64,
    text,
    n
});
record!(Deep {
    maybe,
    maybe_f4,
    maybe_f16,
    maybe_f20,
    maybe_f32,
    maybe_b8,
    maybe_b64,
    list,
    list_f4,
    list_f16,
    list_f20,
    list_f32,
    list_b8,
    list_b64,
    maybe_list,
    inner,
    maybe_inner,
    inners,
    case,
    maybe_case,
    cases
});
record!(Tree { id, blob, kids });
record!(Top {
    deep,
    maybe_deep,
    pair,
    boxed,
    by_bytes,
    by_name,
    set,
    tree,
    text
});

impl Sample for Case {
    fn draw(from: &mut Draws) -> Self {
        match from.below(11) {
            0 => Case::Text(Sample::draw(from)),
            1 => Case::Free(Sample::draw(from)),
            2 => Case::F4(Sample::draw(from)),
            3 => Case::F16(Sample::draw(from)),
            4 => Case::F20(Sample::draw(from)),
            5 => Case::F32(Sample::draw(from)),
            6 => Case::B8(Sample::draw(from)),
            7 => Case::B64(Sample::draw(from)),
            8 => Case::Maybe(Sample::draw(from)),
            9 => Case::Many(Sample::draw(from)),
            _ => Case::Record(Sample::draw(from)),
        }
    }
    fn held(&self, values: &mut Vec<Vec<u8>>) {
        match self {
            Case::Text(_) => (),
            Case::Free(value) => value.held(values),
            Case::F4(value) => value.held(values),
            Case::F16(value) => value.held(values),
            Case::F20(value) => value.held(values),
            Case::F32(value) => value.held(values),
            Case::B8(value) => value.held(values),
            Case::B64(value) => value.held(values),
            Case::Maybe(value) => value.held(values),
            Case::Many(value) => value.held(values),
            Case::Record(value) => value.held(values),
        }
    }
}

// ---------------------------------------------------------------------
// What is handed over, judged.

/// `json` (what was handed over in kind) with each marker's byte value back
/// at its place as hex text: what a reader with the values makes of it.
/// Every value is named there by its marker.
fn put_back(what: &str, out: &Beside) -> String {
    let mark = format!("\"{}", out.marker);
    let mut parts = out.json.split(&mark);
    let mut text = parts.next().unwrap_or_default().to_string();
    let mut named = vec![false; out.bytes.len()];
    for part in parts {
        // (A text that is a marker and the number of a value, 8 hex digits,
        // and nothing else, stands for that value.)
        let n = part
            .get(..9)
            .filter(|head| head.ends_with('"') && !text.ends_with('\\'))
            .and_then(|head| usize::from_str_radix(&head[..8], 16).ok())
            .filter(|n| *n < out.bytes.len());
        match n {
            Some(n) => {
                named[n] = true;
                text.push('"');
                text.push_str(&hex(&out.bytes[n]));
                text.push_str(&part[8..]);
            }
            None => {
                text.push_str(&mark);
                text.push_str(part);
            }
        }
    }
    let unnamed: Vec<usize> = (0..named.len()).filter(|n| !named[*n]).collect();
    assert!(
        unnamed.is_empty(),
        "{what}: no marker names the byte values {unnamed:?} in {}",
        out.json
    );
    text
}

/// What was handed over in kind (`out`) for a value that holds the byte
/// values `held` and is packed as `body`; `packed`: a JSON packed again.
fn judged(
    what: &str,
    mut held: Vec<Vec<u8>>,
    body: &[u8],
    out: Beside,
    packed: impl Fn(&str) -> anyhow::Result<Vec<u8>>,
) {
    // (A map and a set are written in an order of their own: which values,
    // and how many of each, whatever the order.)
    let mut beside = out.bytes.clone();
    beside.sort();
    held.sort();
    assert_eq!(beside, held, "{what}: the byte values beside its JSON");
    let back = put_back(what, &out);
    let again = packed(&back).map_err(|e| format!("{e:#}"));
    assert_eq!(
        again.as_deref(),
        Ok(body),
        "{what}: packed again from {back}"
    );
}

fn result<T: Sample + psio::pssz::PsszPack<Pssz>>(
    reflect: &Reflect,
    method: &str,
    from: &mut Draws,
    seed: u64,
) {
    let value = T::draw(from);
    let mut held = Vec::new();
    value.held(&mut held);
    let body = psio::to_pssz(&value);
    let out = reflect.result_json_beside(method, &body).unwrap();
    judged(
        &format!("the result of {method}, draw {seed}"),
        held,
        &body,
        out,
        |json| reflect.result_body(method, json),
    );
}

fn event<T: Sample + psio::pssz::PsszPack<Pssz>>(
    reflect: &Reflect,
    name: &str,
    from: &mut Draws,
    seed: u64,
) {
    let arguments = T::draw(from);
    let mut held = Vec::new();
    arguments.held(&mut held);
    let body = psio::to_pssz(&arguments);
    let out = reflect.event_args_json_beside(name, &body).unwrap();
    judged(
        &format!("the event {name}, draw {seed}"),
        held,
        &body,
        out,
        |json| reflect.event_body(name, json),
    );
}

/// The digits a marker begins with when no text holds them: as a result
/// with no text has them.
fn digits(reflect: &Reflect) -> String {
    let body = psio::to_pssz(&vec![1u8]);
    reflect.result_json_beside("free", &body).unwrap().marker
}

const DRAWS: u64 = 300;

#[test]
fn no_byte_value_of_a_result_reaches_the_page_as_text() {
    let reflect = reflect();
    let digits = digits(&reflect);
    for seed in 0..DRAWS {
        let from = &mut Draws::of(seed, &digits);
        result::<Top>(&reflect, "top", from, seed);
        result::<Deep>(&reflect, "deep", from, seed);
        result::<Kinds>(&reflect, "kinds", from, seed);
        result::<Case>(&reflect, "case", from, seed);
        result::<Vec<u8>>(&reflect, "free", from, seed);
        result::<[u8; 20]>(&reflect, "fixed", from, seed);
        result::<B8>(&reflect, "bounded", from, seed);
        result::<Option<[u8; 16]>>(&reflect, "maybe", from, seed);
        result::<Vec<Option<B64>>>(&reflect, "list", from, seed);
        result::<(Vec<u8>, String, [u8; 4])>(&reflect, "pair", from, seed);
    }
}

#[test]
fn no_byte_value_of_an_event_reaches_the_page_as_text() {
    let reflect = reflect();
    let digits = digits(&reflect);
    for seed in 0..DRAWS {
        let from = &mut Draws::of(seed, &digits);
        event::<(Top, u32)>(&reflect, "top", from, seed);
        event::<(Case, Case, String)>(&reflect, "cases", from, seed);
        event::<(Vec<u8>, [u8; 32], B8, Option<Vec<u8>>, Vec<[u8; 4]>)>(
            &reflect, "loose", from, seed,
        );
    }
}

#[test]
fn by_its_schema_no_bytes_place_of_this_interface_is_left_in_text() {
    assert_eq!(reflect().bytes_left_in_text(), Vec::<String>::new());
}
