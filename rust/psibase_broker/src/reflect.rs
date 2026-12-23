//! A module's schema read back: its methods called with JSON arguments, its
//! results and events as JSON (with their byte values in the JSON as text,
//! or beside it as bytes), its interface as text or as TypeScript.
//!
//! This is what lets a tool, a script or a web page use any client plugin
//! with no code written for it, and with no packing of its own.
//!
//! The JSON is psio's interoperable form (I-JSON), the one a web page can
//! read without losing anything: bytes (`Vec<u8>`) are ONE STRING OF HEX
//! DIGITS (upper case when written; either case when read); a 64-bit
//! integer is written as a string of digits (and read as that or as a
//! number that fits 2^53); an absent optional is `null`; arguments are an
//! object by parameter name (or an array in order). Written in the JSON, a
//! file's content is hex, twice its size. A host that has the bytes as
//! bytes (a page's `Uint8Array`) hands them over BESIDE the JSON instead,
//! and they are never text: see BYTE VALUES BESIDE THE JSON below. What
//! bounds a byte value is the method's own limit (an icon: 32 KiB), a
//! transaction's size, and 8 MiB a call for the values beside.

use anyhow::{anyhow, Result};
use psio::pssz::schema_ir::{
    AnyType, AnyValue, Array, BoundedList, Func, List, Member, Object, Schema, Struct,
};
use psio::pssz::{Pssz, PsszError};
use psio::pssz_dynamic::json::{
    json_to_pssz, json_to_value, json_to_value_beside, pssz_to_json, value_to_json,
    value_to_json_beside,
};
use psio::pssz_dynamic::{decode_compatible, encode, Value};
use psio::IJson as Json;

// BYTE VALUES BESIDE THE JSON (a page's call, through a host that is not
// Rust: `wasm`). A page's byte value (a `Uint8Array`) is never text on its
// way: it travels as bytes BESIDE the JSON of the arguments, and at its
// place the JSON holds a MARKER: a string of 40 upper-case hex digits, the
// 16 bytes the sender chose for this one message and the value's number
// in the list beside (4 bytes, most significant first). The same form
// carries a result's byte values back, and an event's arguments to the
// views that take them in kind (EVENTS IN KIND below).
//
// The schema decides what a marker is, through psio's own reader: only
// where the method takes bytes does the marker's text become a byte value,
// and only a byte value is replaced. A marker anywhere else is refused in
// words, and so is a value sent beside that no marker names, or one named
// twice. Bytes written as hex text in the JSON are read as before.
//
// A MARKER STANDS AT A BYTES PLACE WHATEVER THAT PLACE TAKES. A marker is
// 20 bytes; the place may take exactly 4, exactly 36, or at most 8. So the
// TEXT of such a call, and of such a result, is read and written by a form
// of the schema in which every bytes place takes any count (`any_count`),
// and that form is for the text alone. It is a copy of the whole schema, so
// it is made ONCE FOR AN INTERFACE, when the interface is read (`Reflect`
// keeps it), and never for a call. What is packed is packed by the
// schema as it is, and what was packed is read by it: THE PLACE'S OWN RULE
// IS JUDGED ON THE BYTES THAT CAME, and never on a marker. A value its
// place does not take is refused in words that say the place, its rule and
// the count that came (`misfit`); bytes written as hex text in the JSON of
// such a call are judged the same way.

/// The most the byte values of one call, of one result, or of one event
/// given in kind, may be together.
pub const MAX_BESIDE_BYTES: usize = 8 * 1024 * 1024;
/// The most byte values one CALL may hold: what a page hands in. What comes
/// out (a result, an event given in kind) holds as many as the plugin
/// answered: its sizes bound it (`MAX_BESIDE_BYTES`, `MAX_BESIDE_JSON`),
/// and no count does.
pub const MAX_BESIDE_VALUES: usize = 64;
/// The most the JSON of one result, or of one event given in kind, may be
/// with its byte values beside it: the text as it is handed over, each
/// marker in its place (what hex makes of `MAX_BESIDE_BYTES`). Many small
/// byte values make that text many times what the plugin packed, a marker
/// each.
pub const MAX_BESIDE_JSON: usize = 16 * 1024 * 1024;
/// The digits of what the sender chose, in a marker.
pub const MARKER_CHOSEN_DIGITS: usize = 32;

/// A result, or an event's arguments, as JSON with its byte values beside
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beside {
    pub json: String,
    /// What every marker in `json` begins with.
    pub marker: String,
    /// The byte values, by the number their marker holds.
    pub bytes: Vec<Vec<u8>>,
}

impl Beside {
    /// `null`, and no byte value.
    fn null() -> Beside {
        Beside {
            json: "null".to_string(),
            marker: upper_hex(&marker_bytes(0)),
            bytes: Vec::new(),
        }
    }
}

// EVENTS IN KIND. An event a plugin sends its views reaches a host as its
// name and its arguments. A view takes the arguments in one of two forms,
// and a host says which forms the views of an app take (`wasm`:
// `events_as`):
//
//   as JSON (`EVENTS_AS_JSON`): bytes are hex text in it (`event_args_json`).
//     This is what a caller with no library reads, and what every host got
//     before there was a choice.
//   in kind (`EVENTS_IN_KIND`): the byte values are BESIDE the JSON, each at
//     its marker, by the rules of a result's (`event_args_json_beside`): NO
//     BYTE VALUE OF IT IS TEXT.
//
// An event comes out once for each form asked for (`event_args`), and a
// form that is not asked for is not made: where only JSON is taken, nothing
// is done for an event that was not done before.

/// A view takes an event's arguments as JSON, bytes as hex text in it.
pub const EVENTS_AS_JSON: u32 = 1;
/// A view takes an event's arguments with their byte values in kind:
/// beside the JSON, each at its marker.
pub const EVENTS_IN_KIND: u32 = 2;

/// Whether `forms` says forms an event comes out in, and nothing else:
/// none (0), `EVENTS_AS_JSON`, `EVENTS_IN_KIND`, or both.
pub fn are_event_forms(forms: u32) -> bool {
    forms & !(EVENTS_AS_JSON | EVENTS_IN_KIND) == 0
}

/// One event's arguments, in each form that was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventArgs {
    /// For the views that take JSON.
    pub json: Option<String>,
    /// For the views that take byte values in kind.
    pub in_kind: Option<Beside>,
    /// Why `in_kind` is `null` with no byte value, where the event could
    /// not be given in kind (`Reflect::event_args_json_beside`).
    pub refused: Option<String>,
}

/// The arguments of the event `name` with the packed arguments `body`, in
/// each of the `forms` asked for (see EVENTS IN KIND); `plugin` is the
/// interface of the app whose plugin sent it (none: `null`, in each form).
/// An event that cannot be given in kind is `null` there, with no byte
/// value, and `refused` says why: it is never text instead.
pub fn event_args(plugin: Option<&Reflect>, name: &str, body: &[u8], forms: u32) -> EventArgs {
    let json = (forms & EVENTS_AS_JSON != 0).then(|| {
        plugin.map_or("null".to_string(), |plugin| {
            plugin.event_args_json(name, body)
        })
    });
    let mut refused = None;
    let in_kind = (forms & EVENTS_IN_KIND != 0).then(|| {
        let found = plugin.map_or(Ok(Beside::null()), |plugin| {
            plugin.event_args_json_beside(name, body)
        });
        found.unwrap_or_else(|why| {
            refused = Some(format!("{why:#}"));
            Beside::null()
        })
    });
    EventArgs {
        json,
        in_kind,
        refused,
    }
}

fn upper_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// The 16 bytes a marker begins with, from their 32 upper-case hex digits.
fn chosen(marker: &str) -> Result<[u8; 16]> {
    let digits = marker.as_bytes();
    let fits = digits.len() == MARKER_CHOSEN_DIGITS
        && digits
            .iter()
            .all(|d| d.is_ascii_digit() || (b'A'..=b'F').contains(d));
    if !fits {
        return Err(anyhow!(
            "what marks the byte values is not {MARKER_CHOSEN_DIGITS} upper-case hex digits"
        ));
    }
    let mut out = [0u8; 16];
    for (i, pair) in digits.chunks_exact(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
    }
    Ok(out)
}

/// That a call's byte values are no more than a call holds, by their count
/// and together.
fn within(bytes: &[Vec<u8>]) -> Result<()> {
    if bytes.len() > MAX_BESIDE_VALUES {
        return Err(anyhow!(
            "{} byte values are more than one call holds ({MAX_BESIDE_VALUES})",
            bytes.len()
        ));
    }
    within_together(bytes)
}

/// That byte values are together no more than is taken, however many.
fn within_together(bytes: &[Vec<u8>]) -> Result<()> {
    let total: usize = bytes.iter().map(Vec::len).sum();
    if total > MAX_BESIDE_BYTES {
        return Err(anyhow!(
            "byte values of {total} bytes together are more than is taken ({MAX_BESIDE_BYTES} bytes)"
        ));
    }
    Ok(())
}

/// Every value in `value` that holds no other, in order.
fn each_leaf(value: &mut Value, visit: &mut impl FnMut(&mut Value) -> Result<()>) -> Result<()> {
    match value {
        Value::Sequence(items) => items.iter_mut().try_for_each(|v| each_leaf(v, visit)),
        Value::Record(members) => members
            .iter_mut()
            .try_for_each(|(_, v)| each_leaf(v, visit)),
        Value::Optional(Some(inner)) => each_leaf(inner, visit),
        Value::Variant { value, .. } => each_leaf(value, visit),
        leaf => visit(leaf),
    }
}

/// Whether `ty` is a bytes place (psio's `hex`: a list, a bounded list or a
/// fixed count of bytes), alone or inside optionals.
pub(crate) fn holds_bytes(schema: &Schema, ty: &AnyType) -> bool {
    match schema.resolve(ty).map(|ty| &ty.value) {
        Ok(AnyValue::Custom(custom)) => custom.id == "hex",
        Ok(AnyValue::Option(inner)) => holds_bytes(schema, &inner.r#type),
        _ => false,
    }
}

/// `ty` (a type of a copy of `schema`) with every bytes place in it taking
/// any count: a fixed count and a bounded list of bytes become a list, and
/// a member that is bytes loses the rule of its own (`lengthBound`).
fn loosen(schema: &Schema, ty: &mut AnyType) {
    match &mut ty.value {
        AnyValue::Custom(custom) if custom.id == "hex" => {
            let item = match schema.resolve(&custom.r#type).map(|inner| &inner.value) {
                Ok(AnyValue::Array(array)) => Some(array.r#type.clone()),
                Ok(AnyValue::BoundedList(list)) => Some(list.r#type.clone()),
                _ => None,
            };
            if let Some(item) = item {
                custom.r#type = Box::new(AnyType::new(AnyValue::List(List { r#type: item })));
            }
        }
        AnyValue::Custom(custom) => loosen(schema, &mut custom.r#type),
        AnyValue::Struct(Struct { members, .. }) | AnyValue::Object(Object { members, .. }) => {
            for member in members {
                if holds_bytes(schema, &member.r#type) {
                    member.attributes.retain(|a| a.name != "lengthBound");
                }
                loosen(schema, &mut member.r#type);
            }
        }
        AnyValue::Variant(variant) => variant
            .members
            .iter_mut()
            .for_each(|member| loosen(schema, &mut member.r#type)),
        AnyValue::Tuple(tuple) => tuple
            .members
            .iter_mut()
            .for_each(|member| loosen(schema, member)),
        AnyValue::Array(Array { r#type, .. })
        | AnyValue::List(List { r#type })
        | AnyValue::BoundedList(BoundedList { r#type, .. }) => loosen(schema, r#type),
        AnyValue::Option(inner) => loosen(schema, &mut inner.r#type),
        AnyValue::Nested(inner) => loosen(schema, &mut inner.r#type),
        _ => (),
    }
}

/// THE FORM OF `schema` IN WHICH EVERY BYTES PLACE TAKES ANY COUNT: for the
/// text of a call or of a result whose byte values are beside it, where a
/// marker stands at the place. Nothing is packed or unpacked by it. (A copy
/// of the whole schema: `Reflect` makes it once and keeps it.)
fn any_count(schema: &Schema) -> Schema {
    let mut loose = schema.clone();
    for named in &mut loose.types {
        loosen(schema, &mut named.r#type);
    }
    loose
}

/// What a bytes place takes, by its own rule.
#[derive(Clone, Copy)]
pub(crate) enum Takes {
    Exactly(u64),
    AtMost(u64),
    AtLeast(u64),
}

fn n_bytes(count: u64) -> String {
    match count {
        1 => "1 byte".to_string(),
        count => format!("{count} bytes"),
    }
}

/// That `place` does not take `came` bytes, by the first of `rules` that
/// says so; none, where it takes them.
fn not_taken(place: &str, rules: &[Takes], came: usize) -> Option<String> {
    let came = came as u64;
    rules.iter().find_map(|rule| {
        let (broken, takes, count) = match *rule {
            Takes::Exactly(count) => (came != count, "exactly", count),
            Takes::AtMost(count) => (came > count, "at most", count),
            Takes::AtLeast(count) => (came < count, "at least", count),
        };
        broken.then(|| {
            format!(
                "`{place}` takes {takes} {}, and {} came",
                n_bytes(count),
                n_bytes(came)
            )
        })
    })
}

/// A member's own rule for its count (`lengthBound`: `max=N`, `exact=N`,
/// `min=N`, separated by commas).
pub(crate) fn member_rules(member: &Member) -> Vec<Takes> {
    member
        .attributes
        .iter()
        .filter(|a| a.name == "lengthBound")
        .filter_map(|a| a.value.as_deref())
        .flat_map(|rules| rules.split(','))
        .filter_map(|rule| {
            let (name, count) = rule.split_once('=')?;
            let count = count.trim().parse().ok()?;
            match name.trim() {
                "exact" => Some(Takes::Exactly(count)),
                "max" => Some(Takes::AtMost(count)),
                "min" => Some(Takes::AtLeast(count)),
                _ => None,
            }
        })
        .collect()
}

/// THE FIRST BYTE VALUE IN `value` THAT ITS PLACE DOES NOT TAKE, in words
/// that say the place (`place`, and on from there by member, alternative
/// and element), its rule and the count that came. For the words alone:
/// whether a value is packed is psio's to judge, by the schema, and this is
/// asked only of a value psio has refused.
fn misfit(
    schema: &Schema,
    ty: &AnyType,
    value: &Value,
    place: &str,
    depth: usize,
) -> Option<String> {
    if depth > 64 {
        return None;
    }
    let inside =
        |ty: &AnyType, value: &Value, place: &str| misfit(schema, ty, value, place, depth + 1);
    match (&schema.resolve(ty).ok()?.value, value) {
        (AnyValue::Custom(custom), Value::Bytes(bytes)) if custom.id == "hex" => {
            let rule = match &schema.resolve(&custom.r#type).ok()?.value {
                AnyValue::Array(array) => Takes::Exactly(array.len),
                AnyValue::BoundedList(list) => Takes::AtMost(list.maxCount),
                _ => return None,
            };
            not_taken(place, &[rule], bytes.len())
        }
        // (Whatever else is around a place: a box, say.)
        (AnyValue::Custom(custom), value) => inside(&custom.r#type, value, place),
        (AnyValue::Option(inner), Value::Optional(Some(value))) => {
            inside(&inner.r#type, value, place)
        }
        (AnyValue::Nested(inner), value) => inside(&inner.r#type, value, place),
        (
            AnyValue::Struct(Struct { members, .. }) | AnyValue::Object(Object { members, .. }),
            Value::Record(fields),
        ) => fields.iter().find_map(|(name, value)| {
            let member = members.iter().find(|member| &member.name == name)?;
            let place = match place {
                "" => name.clone(),
                place => format!("{place}.{name}"),
            };
            // (The member's own rule, where it has one: of the bytes, also
            // inside an optional.)
            let mut bytes = value;
            while let Value::Optional(Some(inner)) = bytes {
                bytes = inner;
            }
            let own = match bytes {
                Value::Bytes(bytes) if holds_bytes(schema, &member.r#type) => {
                    not_taken(&place, &member_rules(member), bytes.len())
                }
                _ => None,
            };
            own.or_else(|| inside(&member.r#type, value, &place))
        }),
        (AnyValue::Variant(variant), Value::Variant { selector, value }) => {
            let member = variant.members.get(*selector)?;
            inside(&member.r#type, value, &format!("{place}.{}", member.name))
        }
        (AnyValue::Tuple(tuple), Value::Sequence(items)) => tuple
            .members
            .iter()
            .zip(items)
            .enumerate()
            .find_map(|(n, (ty, value))| inside(ty, value, &format!("{place}[{n}]"))),
        (
            AnyValue::Array(Array { r#type, .. })
            | AnyValue::List(List { r#type })
            | AnyValue::BoundedList(BoundedList { r#type, .. }),
            Value::Sequence(items),
        ) => items
            .iter()
            .enumerate()
            .find_map(|(n, value)| inside(r#type, value, &format!("{place}[{n}]"))),
        _ => None,
    }
}

/// A type as a person reads it.
pub fn type_text(schema: &Schema, ty: &AnyType) -> String {
    match &ty.value {
        // `@N` is a type with no name of its own: what it is, is written out.
        AnyValue::Type(named) if named.r#type.starts_with('@') => match schema.get(&named.r#type) {
            Some(inner) => type_text(schema, inner),
            None => named.r#type.clone(),
        },
        AnyValue::Type(named) => named.r#type.clone(),
        AnyValue::Int(int) => format!("{}{}", if int.isSigned { "i" } else { "u" }, int.bits),
        AnyValue::Float(float) => format!("f{}", float.exp + float.mantissa + 1),
        AnyValue::List(list) => format!("[{}]", type_text(schema, &list.r#type)),
        AnyValue::BoundedList(list) => {
            format!("[{}; ≤{}]", type_text(schema, &list.r#type), list.maxCount)
        }
        AnyValue::Array(array) => format!("[{}; {}]", type_text(schema, &array.r#type), array.len),
        AnyValue::Option(option) => format!("{}?", type_text(schema, &option.r#type)),
        AnyValue::Tuple(tuple) => {
            format!(
                "({})",
                tuple
                    .members
                    .iter()
                    .map(|m| type_text(schema, m))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        AnyValue::Custom(custom) if custom.id == "utf8" => "string".to_string(),
        AnyValue::Custom(custom) => custom.id.clone(),
        AnyValue::Nested(nested) => format!("nested {}", type_text(schema, &nested.r#type)),
        AnyValue::Struct(s) => members(schema, &s.members),
        AnyValue::Object(o) => members(schema, &o.members),
        AnyValue::Variant(v) => v
            .members
            .iter()
            .map(|m| m.name.clone())
            .collect::<Vec<_>>()
            .join(" | "),
        AnyValue::Enum(e) => e
            .members
            .iter()
            .map(|m| m.name.clone())
            .collect::<Vec<_>>()
            .join(" | "),
        AnyValue::Resource(r) => r.name.clone(),
    }
}

fn members(schema: &Schema, members: &[psio::pssz::schema_ir::Member]) -> String {
    let list: Vec<String> = members
        .iter()
        .map(|m| format!("{}: {}", m.name, type_text(schema, &m.r#type)))
        .collect();
    format!("{{ {} }}", list.join(", "))
}

fn signature(schema: &Schema, func: &Func) -> String {
    let params: Vec<String> = func
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name, type_text(schema, &p.r#type)))
        .collect();
    match &func.result {
        Some(result) => format!(
            "{}({}) -> {}",
            func.name,
            params.join(", "),
            type_text(schema, result)
        ),
        None => format!("{}({})", func.name, params.join(", ")),
    }
}

/// What `clpsi describe` prints.
pub fn describe(service: &str, schema: &Schema) -> String {
    let mut out = String::new();
    for interface in &schema.interfaces {
        let what = if interface.name.ends_with(".events") {
            "events of"
        } else {
            "methods of"
        };
        out.push_str(&format!("{what} {}\n", interface.name));
        for func in &interface.funcs {
            out.push_str(&format!("  {}\n", signature(schema, func)));
        }
        out.push('\n');
    }
    let tables: Vec<&psio::pssz::schema_ir::Member> = schema
        .types
        .iter()
        .filter(|t| t.name.starts_with("table."))
        .collect();
    if !tables.is_empty() {
        out.push_str(&format!("tables of {service}\n"));
        for table in tables {
            let row = schema
                .resolve(&table.r#type)
                .map(|t| type_text(schema, t))
                .unwrap_or_default();
            out.push_str(&format!(
                "  {} {row}\n",
                table.name.trim_start_matches("table.")
            ));
        }
        out.push('\n');
    }
    let named: Vec<String> = schema
        .types
        .iter()
        .filter(|t| !t.name.starts_with('@') && !t.name.contains('.'))
        .map(|t| format!("  {} = {}\n", t.name, type_text(schema, &t.r#type)))
        .collect();
    if !named.is_empty() {
        out.push_str("types\n");
        out.extend(named);
    }
    out
}

/// A JSON string.
pub fn quoted(text: &str) -> String {
    psio::to_json(&text.to_string())
}

/// What a result's markers begin with: the `n`-th choice (the next is taken
/// only where a text of the result holds the one before).
fn marker_bytes(n: u32) -> [u8; 16] {
    let mut out = *b"\xFFpsi:beside:\0\0\0\0";
    out[12..].copy_from_slice(&n.to_be_bytes());
    out
}

/// A module's interface, by its schema.
pub struct Reflect {
    pub service: String,
    /// The schema as the module gave it. It is read, and never changed
    /// after `of`: `any_count` is its form as it was then.
    pub schema: Schema,
    /// `schema` with every bytes place taking any count (see `any_count`).
    any_count: Schema,
}

impl Reflect {
    /// From the packed schema a module's `schema` export gives.
    pub fn new(service: &str, packed: &[u8]) -> Result<Reflect> {
        let schema: Schema =
            psio::from_pssz(packed).map_err(|e| anyhow!("{service}: not a schema: {e}"))?;
        Reflect::of(service, schema)
    }

    pub fn of(service: &str, schema: Schema) -> Result<Reflect> {
        schema
            .check_ir_version()
            .map_err(|e| anyhow!("{service}: its schema: {e}"))?;
        Ok(Reflect {
            service: service.to_string(),
            any_count: any_count(&schema),
            schema,
        })
    }

    /// For the text of a call or of a result whose byte values are beside
    /// it: the kept form of the schema, and the form of `ty` (one method's
    /// arguments or its result), in which every bytes place takes any
    /// count. Only `ty` is copied here.
    fn any_count(&self, ty: &AnyType) -> (&Schema, AnyType) {
        let mut root = ty.clone();
        loosen(&self.schema, &mut root);
        (&self.any_count, root)
    }

    /// The method or event `name`, and the interface it is of.
    pub fn func(&self, name: &str, events: bool) -> Option<(&str, &Func)> {
        self.schema
            .interfaces
            .iter()
            .filter(|i| i.name.ends_with(".events") == events)
            .find_map(|i| {
                i.funcs
                    .iter()
                    .find(|f| f.name == name)
                    .map(|f| (i.name.as_str(), f))
            })
    }

    fn arguments(&self, interface: &str, method: &str) -> Result<&AnyType> {
        self.schema
            .get(&format!("{interface}.{method}"))
            .ok_or_else(|| anyhow!("the schema has no arguments for {method}"))
    }

    pub fn method(&self, method: &str) -> Result<(&str, &Func)> {
        self.func(method, false)
            .ok_or_else(|| anyhow!("{} has no method `{method}`", self.service))
    }

    /// A method's arguments, JSON to packed.
    pub fn request_body(&self, method: &str, json: &str) -> Result<Vec<u8>> {
        let (interface, func) = self.method(method)?;
        let json = if json.trim().is_empty() { "{}" } else { json };
        json_to_pssz::<Json>(
            &self.schema,
            self.arguments(interface, method)?,
            json.as_bytes(),
        )
        .map_err(|e| anyhow!("the arguments of {}: {e}", signature(&self.schema, func)))
    }

    /// A method's arguments, JSON to packed, with the byte values that came
    /// BESIDE the JSON (see BYTE VALUES BESIDE THE JSON): each takes the
    /// place of its marker, which must stand where the method takes bytes.
    /// What the place takes (any count, a fixed count, at most so many) is
    /// judged on the value that came, when it is packed.
    pub fn request_body_beside(
        &self,
        method: &str,
        json: &str,
        marker: &str,
        bytes: Vec<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        let (interface, func) = self.method(method)?;
        let of =
            |e: anyhow::Error| anyhow!("the arguments of {}: {e}", signature(&self.schema, func));
        let chosen = chosen(marker).map_err(of)?;
        within(&bytes).map_err(of)?;
        let json = if json.trim().is_empty() { "{}" } else { json };
        let ty = self.arguments(interface, method)?;
        // (The text is read with every bytes place taking any count: a
        // marker is 20 bytes, whatever its place takes.)
        let (loose, read_as) = self.any_count(ty);
        let mut value = json_to_value::<Json>(loose, &read_as, json.as_bytes())
            .map_err(|e| of(anyhow!("{e}")))?;
        let mut beside: Vec<Option<Vec<u8>>> = bytes.into_iter().map(Some).collect();
        each_leaf(&mut value, &mut |leaf| {
            match leaf {
                Value::Bytes(found) if found.len() == 20 && found[..16] == chosen => {
                    let n = u32::from_be_bytes([found[16], found[17], found[18], found[19]]) as usize;
                    let Some(slot) = beside.get_mut(n) else {
                        return Err(anyhow!("a marker names the byte value {n}, and no such value came with the call"));
                    };
                    let Some(taken) = slot.take() else {
                        return Err(anyhow!("the byte value {n} is named twice"));
                    };
                    *found = taken;
                }
                Value::String(text) if text.to_ascii_uppercase().contains(marker) => {
                    return Err(anyhow!("a byte value was sent where text is taken"));
                }
                _ => (),
            }
            Ok(())
        })
        .map_err(of)?;
        if let Some(n) = beside.iter().position(Option::is_some) {
            return Err(of(anyhow!(
                "the byte value {n} was sent where the method takes no bytes"
            )));
        }
        // (Packed by the schema as it is: each place's own rule, on the
        // bytes that came.)
        encode::<Pssz>(&self.schema, ty, &value).map_err(|e| {
            of(match misfit(&self.schema, ty, &value, "", 0) {
                Some(said) => anyhow!(said),
                None => anyhow!("{e}"),
            })
        })
    }

    /// A method's result, packed to JSON with its byte values BESIDE it
    /// (see BYTE VALUES BESIDE THE JSON); `null` and none for a method
    /// with no result.
    pub fn result_json_beside(&self, method: &str, body: &[u8]) -> Result<Beside> {
        let (_, func) = self.method(method)?;
        match &func.result {
            None => Ok(Beside::null()),
            Some(result) => self
                .json_beside(result, body)
                .map_err(|e| anyhow!("the result of {method}: {e}")),
        }
    }

    /// An event's arguments, packed to JSON (an object by parameter name)
    /// with their byte values BESIDE it (see BYTE VALUES BESIDE THE JSON):
    /// what `event_args_json` gives, with a marker at each bytes place and
    /// no byte value as text. `null` and none for an event the schema does
    /// not know, as there. Arguments that cannot be given so (they are not
    /// read by the schema, or they are over a bound of what comes out:
    /// `MAX_BESIDE_BYTES`, `MAX_BESIDE_JSON`) are refused in words.
    pub fn event_args_json_beside(&self, name: &str, body: &[u8]) -> Result<Beside> {
        let known = self
            .func(name, true)
            .and_then(|(interface, _)| self.arguments(interface, name).ok());
        match known {
            None => Ok(Beside::null()),
            Some(arguments) => self
                .json_beside(arguments, body)
                .map_err(|e| anyhow!("the arguments of the event {name}: {e}")),
        }
    }

    /// What is packed in `body` as `ty` (a method's result, an event's
    /// arguments), to JSON with its byte values BESIDE it.
    pub(crate) fn json_beside(&self, ty: &AnyType, body: &[u8]) -> Result<Beside> {
        let mut value = decode_compatible::<Pssz>(&self.schema, ty, body)
            .map_err(|e| anyhow!("{e}"))?
            .value;
        // What marks these byte values is in none of the texts: a text of
        // the plugin's is never taken for a marker.
        let mut texts: Vec<String> = Vec::new();
        each_leaf(&mut value, &mut |leaf| {
            if let Value::String(text) = leaf {
                if text.len() >= MARKER_CHOSEN_DIGITS {
                    texts.push(text.clone());
                }
            }
            Ok(())
        })?;
        let chosen = (0..=texts.len() as u32)
            .map(marker_bytes)
            .find(|c| {
                let digits = upper_hex(c);
                !texts.iter().any(|t| t.contains(&digits))
            })
            .ok_or_else(|| anyhow!("its byte values could not be marked"))?;
        // WHICH VALUES ARE BYTE VALUES IS THE SCHEMA'S TO SAY, through psio's
        // own writer: it hands over the bytes of each bytes place, in the
        // order of the text, and leaves the place empty in the text. (A
        // number of 256 bits is 32 bytes too, and is no byte value.)
        let mut bytes: Vec<Vec<u8>> = Vec::new();
        let text = value_to_json_beside::<Json>(&self.schema, ty, &value, None, &mut bytes)
            .map_err(|e| anyhow!("{e}"))?;
        // WHAT COMES OUT IS BOUNDED BY ITS SIZES, AND BY NO COUNT: its byte
        // values together, and the text that is handed over, which is this
        // one with a marker in each empty place. Both are judged before
        // that text is made.
        within_together(&bytes)?;
        let handed = text.len() + bytes.len() * (MARKER_CHOSEN_DIGITS + 8);
        if handed > MAX_BESIDE_JSON {
            return Err(anyhow!(
                "its JSON of {handed} bytes, with the markers of its {} byte values, is more than is handed over ({MAX_BESIDE_JSON} bytes)",
                bytes.len()
            ));
        }
        if bytes.is_empty() {
            return Ok(Beside {
                json: text,
                marker: upper_hex(&chosen),
                bytes,
            });
        }
        // Each of those places then holds its marker: the text is read with
        // the markers for the bytes, and written with them as the text they
        // are; both by the form in which a bytes place takes any count (a
        // marker is 20 bytes, whatever its place takes).
        let (loose, write_as) = self.any_count(ty);
        let mut marker_of = |n: usize| -> std::result::Result<Vec<u8>, PsszError> {
            let mut mark = chosen.to_vec();
            mark.extend_from_slice(&(n as u32).to_be_bytes());
            Ok(mark)
        };
        let (marked, _) =
            json_to_value_beside::<Json>(loose, &write_as, text.as_bytes(), None, &mut marker_of)
                .map_err(|e| anyhow!("{e}"))?;
        let json = value_to_json::<Json>(loose, &write_as, &marked).map_err(|e| anyhow!("{e}"))?;
        Ok(Beside {
            json,
            marker: upper_hex(&chosen),
            bytes,
        })
    }

    /// A method's arguments, packed to JSON (an object by parameter name).
    pub fn request_json(&self, method: &str, body: &[u8]) -> Result<String> {
        let (interface, _) = self.method(method)?;
        let (text, _) =
            pssz_to_json::<Json>(&self.schema, self.arguments(interface, method)?, body)
                .map_err(|e| anyhow!("the arguments of {method}: {e}"))?;
        Ok(text)
    }

    /// A method's result, packed to JSON; `null` for a method with none.
    pub fn result_json(&self, method: &str, body: &[u8]) -> Result<String> {
        let (_, func) = self.method(method)?;
        match &func.result {
            None => Ok("null".to_string()),
            Some(result) => {
                let (text, _) = pssz_to_json::<Json>(&self.schema, result, body)
                    .map_err(|e| anyhow!("the result of {method}: {e}"))?;
                Ok(text)
            }
        }
    }

    /// A method's result, JSON to packed; nothing for a method with none.
    pub fn result_body(&self, method: &str, json: &str) -> Result<Vec<u8>> {
        let (_, func) = self.method(method)?;
        match &func.result {
            None => Ok(Vec::new()),
            Some(result) => json_to_pssz::<Json>(&self.schema, result, json.as_bytes())
                .map_err(|e| anyhow!("the result of {method}: {e}")),
        }
    }

    /// An event's arguments as JSON, bytes as hex text in it; `null` for
    /// one the schema does not know, or whose packed arguments it does not
    /// read.
    pub fn event_args_json(&self, name: &str, body: &[u8]) -> String {
        self.func(name, true)
            .and_then(|(interface, _)| self.arguments(interface, name).ok())
            .and_then(|ty| pssz_to_json::<Json>(&self.schema, ty, body).ok())
            .map(|(text, _)| text)
            .unwrap_or_else(|| "null".to_string())
    }

    /// An event's arguments, JSON (an object by parameter name) to packed:
    /// what a host that was handed an event as JSON (a page's host, by the
    /// supervisor's frame) gives a view that is a module.
    pub fn event_body(&self, name: &str, json: &str) -> Result<Vec<u8>> {
        let (interface, _) = self
            .func(name, true)
            .ok_or_else(|| anyhow!("{} has no event `{name}`", self.service))?;
        json_to_pssz::<Json>(
            &self.schema,
            self.arguments(interface, name)?,
            json.as_bytes(),
        )
        .map_err(|e| anyhow!("the arguments of the event {name}: {e}"))
    }

    /// `{"event": name, "args": {...}}`
    pub fn event_json(&self, name: &str, body: &[u8]) -> String {
        format!(
            "{{\"event\":{},\"args\":{}}}",
            quoted(name),
            self.event_args_json(name, body)
        )
    }
}

// ---------------------------------------------------------------------
// TypeScript: the interface a web view is typed with.

fn ts_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn ts_members(schema: &Schema, members: &[psio::pssz::schema_ir::Member]) -> String {
    if members.is_empty() {
        return "{}".to_string();
    }
    let list: Vec<String> = members
        .iter()
        .map(|m| format!("{}: {}", m.name, ts_type(schema, &m.r#type)))
        .collect();
    format!("{{ {} }}", list.join("; "))
}

/// A type as TypeScript sees its JSON.
pub fn ts_type(schema: &Schema, ty: &AnyType) -> String {
    match &ty.value {
        AnyValue::Type(named) if named.r#type.starts_with('@') => match schema.get(&named.r#type) {
            Some(inner) => ts_type(schema, inner),
            None => "unknown".to_string(),
        },
        AnyValue::Type(named) => ts_name(&named.r#type),
        AnyValue::Int(_) | AnyValue::Float(_) => "number".to_string(),
        AnyValue::List(list) => ts_list(schema, &list.r#type),
        AnyValue::BoundedList(list) => ts_list(schema, &list.r#type),
        AnyValue::Array(array) => ts_list(schema, &array.r#type),
        AnyValue::Option(option) => format!("{} | null", ts_type(schema, &option.r#type)),
        AnyValue::Tuple(tuple) => {
            format!(
                "[{}]",
                tuple
                    .members
                    .iter()
                    .map(|m| ts_type(schema, m))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        AnyValue::Custom(custom) if custom.id == "bool" => "boolean".to_string(),
        // Text, and whatever has a text form of its own (an account, a time).
        AnyValue::Custom(_) => "string".to_string(),
        AnyValue::Nested(nested) => ts_type(schema, &nested.r#type),
        AnyValue::Struct(s) => ts_members(schema, &s.members),
        AnyValue::Object(o) => ts_members(schema, &o.members),
        AnyValue::Variant(v) => v
            .members
            .iter()
            .map(|m| format!("{{ {}: {} }}", m.name, ts_type(schema, &m.r#type)))
            .collect::<Vec<_>>()
            .join(" | "),
        AnyValue::Enum(e) => e
            .members
            .iter()
            .map(|m| quoted(&m.name))
            .collect::<Vec<_>>()
            .join(" | "),
        AnyValue::Resource(_) => "unknown".to_string(),
    }
}

fn ts_list(schema: &Schema, item: &AnyType) -> String {
    let mut inner = item;
    while let AnyValue::Type(named) = &inner.value {
        match schema.get(&named.r#type) {
            Some(next) => inner = next,
            None => break,
        }
    }
    // Bytes are a string of hex digits in JSON.
    if matches!(&inner.value, AnyValue::Int(int) if int.bits == 8 && !int.isSigned) {
        return "string /* hex */".to_string();
    }
    let text = ts_type(schema, item);
    if text.contains(' ') {
        format!("({text})[]")
    } else {
        format!("{text}[]")
    }
}

/// The module's interface as TypeScript: its named types, and the two maps
/// `clientPlugin<Methods, Events>()` of common-lib's `client-plugin.ts`
/// takes. Generated, so a view's calls are checked against what the
/// plugin really answers.
pub fn typescript(service: &str, schema: &Schema) -> String {
    let mut out = format!(
        "// GENERATED from the schema of the client plugin `{service}` (`clpsi describe {service} --typescript`).\n// Do not edit: generate it again when the plugin's interface changes.\n\n"
    );
    for named in schema
        .types
        .iter()
        .filter(|t| !t.name.starts_with('@') && !t.name.contains('.'))
    {
        out.push_str(&format!(
            "export type {} = {};\n",
            ts_name(&named.name),
            ts_type(schema, &named.r#type)
        ));
    }
    let mut title = ts_name(service);
    if let Some(first) = title.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    for events in [false, true] {
        out.push_str(&format!(
            "\nexport type {title}{} = {{\n",
            if events { "Events" } else { "Methods" }
        ));
        for interface in schema
            .interfaces
            .iter()
            .filter(|i| i.name.ends_with(".events") == events)
        {
            for func in &interface.funcs {
                let params: Vec<String> = func
                    .params
                    .iter()
                    .map(|p| format!("{}: {}", p.name, ts_type(schema, &p.r#type)))
                    .collect();
                let args = if params.is_empty() {
                    "{}".to_string()
                } else {
                    format!("{{ {} }}", params.join("; "))
                };
                if events {
                    out.push_str(&format!("    {}: {args};\n", func.name));
                } else {
                    let result = func
                        .result
                        .as_ref()
                        .map_or("null".to_string(), |r| ts_type(schema, r));
                    out.push_str(&format!(
                        "    {}: {{ args: {args}; result: {result} }};\n",
                        func.name
                    ));
                }
            }
        }
        out.push_str("};\n");
    }
    out
}
