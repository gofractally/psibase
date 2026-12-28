//! THE BYTES PLACES OF AN INTERFACE, FOUND BY ITS SCHEMA: the guard that no
//! method and no event brings a byte value to a page as text, when the page
//! takes byte values in kind ([`reflect`](crate::reflect), BYTE VALUES
//! BESIDE THE JSON and EVENTS IN KIND).
//!
//! What goes out to a page is a method's result and an event's arguments.
//! [`Reflect::bytes_places`] walks the schema of both, down through
//! records, alternatives, tuples, lists, optionals, maps and sets, boxes
//! and values packed as bytes of their own, and names every bytes place it
//! finds.
//!
//! [`Reflect::bytes_left_in_text`] then TRIES each of them. It makes a
//! value of the result (of the arguments) in which that place holds bytes,
//! packs it as a plugin would, has it written as it is written for a page
//! that takes byte values in kind, and says the place when a byte value of
//! that value did not come beside the JSON or is not named there by its
//! marker. It also says a place it could not try: nothing passes by not
//! being looked at.
//!
//! An app's own tests call it on the schema of the app's client plugin:
//!
//! ```text
//! let reflect = Reflect::of("tokens", schema)?;
//! assert_eq!(reflect.bytes_left_in_text(), Vec::<String>::new());
//! ```

use crate::reflect::{holds_bytes, member_rules, Reflect, Takes};
use anyhow::{anyhow, Result};
use psio::pssz::schema_ir::{AnyType, AnyValue, Array, BoundedList, List, Object, Schema, Struct};
use psio::pssz::Pssz;
use psio::pssz_dynamic::{encode, Value};

/// Deeper than this nothing is walked and nothing is made.
const DEEPEST: usize = 64;

/// A bytes place of a type.
struct Place {
    /// As the words of a refusal say a place: by member and alternative
    /// (`.name`), item of a tuple (`[0]`) and element of a list (`[]`).
    path: String,
    /// The choices on the way to it, in order: which member of each
    /// record, which alternative of each variant, which item of each tuple.
    route: Vec<usize>,
}

/// What a named type is called where it is used, if `ty` is that.
fn name_of(ty: &AnyType) -> Option<&str> {
    match &ty.value {
        AnyValue::Type(named) => Some(named.r#type.as_str()),
        _ => None,
    }
}

/// THE WALK: every bytes place of a type, into `found`.
struct Walk<'a> {
    schema: &'a Schema,
    /// The choices made on the way to where the walk is.
    route: Vec<usize>,
    /// The types the walk is inside of, by what each is called where it is
    /// used (nothing, for one with no name).
    inside: Vec<&'a str>,
    found: Vec<Place>,
}

impl<'a> Walk<'a> {
    fn place(&mut self, path: &str) {
        self.found.push(Place {
            path: path.to_string(),
            route: self.route.clone(),
        });
    }

    fn find(&mut self, ty: &'a AnyType, path: &str) {
        let name = name_of(ty).unwrap_or_default();
        // (A type that holds itself is walked once: inside itself its
        // places are the same ones again, written by the same lines.)
        if !name.is_empty() && self.inside.contains(&name) {
            return;
        }
        // (What cannot be walked is a place all the same: trying it says
        // why.)
        let schema = self.schema;
        let resolved = match schema.resolve(ty) {
            Ok(resolved) if self.inside.len() < DEEPEST => resolved,
            _ => return self.place(path),
        };
        self.inside.push(name);
        let under = |name: &str| match path {
            "" => name.to_string(),
            path => format!("{path}.{name}"),
        };
        match &resolved.value {
            AnyValue::Custom(custom) if custom.id == "hex" => self.place(path),
            // (A map, a set, a box, a time, a type of the app's own: what
            // is inside it.)
            AnyValue::Custom(custom) => self.find(&custom.r#type, path),
            AnyValue::Nested(nested) => self.find(&nested.r#type, path),
            AnyValue::Option(inner) => self.find(&inner.r#type, path),
            AnyValue::List(List { r#type })
            | AnyValue::BoundedList(BoundedList { r#type, .. })
            | AnyValue::Array(Array { r#type, .. }) => self.find(r#type, &format!("{path}[]")),
            AnyValue::Struct(Struct { members, .. }) | AnyValue::Object(Object { members, .. }) => {
                for (n, member) in members.iter().enumerate() {
                    self.chosen(n, &member.r#type, &under(&member.name));
                }
            }
            AnyValue::Variant(variant) => {
                for (n, member) in variant.members.iter().enumerate() {
                    self.chosen(n, &member.r#type, &under(&member.name));
                }
            }
            AnyValue::Tuple(tuple) => {
                for (n, member) in tuple.members.iter().enumerate() {
                    self.chosen(n, member, &format!("{path}[{n}]"));
                }
            }
            AnyValue::Int(_)
            | AnyValue::Float(_)
            | AnyValue::Enum(_)
            | AnyValue::Resource(_)
            | AnyValue::Type(_) => (),
        }
        self.inside.pop();
    }

    /// What is under the choice `n` of a record, a variant or a tuple.
    fn chosen(&mut self, n: usize, ty: &'a AnyType, path: &str) {
        self.route.push(n);
        self.find(ty, path);
        self.route.pop();
    }
}

fn places(schema: &Schema, ty: &AnyType) -> Vec<Place> {
    let mut walk = Walk {
        schema,
        route: Vec::new(),
        inside: Vec::new(),
        found: Vec::new(),
    };
    walk.find(ty, "");
    walk.found
}

/// A VALUE MADE TO TRY A PLACE. On the way to the place, what holds it is
/// there: an optional is some, a list has one element, a variant is the
/// alternative chosen. Off the way everything is the least there is: an
/// optional is none, a list is empty, a number is 0. `made` counts the
/// byte values of the value: the place's own, and those beside it that are
/// never absent (an empty one is a byte value too). `reached`: the place's
/// own is among them.
struct Made<'a> {
    schema: &'a Schema,
    inside: Vec<&'a str>,
    made: usize,
    reached: bool,
}

impl<'a> Made<'a> {
    /// A value of `ty`. `on`: the place is in it, by the choices `route`
    /// has left. `rules`: the rule of the member this is, where it has one
    /// for its bytes.
    fn value(
        &mut self,
        ty: &'a AnyType,
        on: bool,
        route: &mut std::slice::Iter<'_, usize>,
        rules: &[Takes],
    ) -> Result<Value> {
        // (A type inside itself once more is made: off the way to the
        // place, where the way goes through that type. A second time has
        // no end.)
        let name = name_of(ty).unwrap_or_default();
        let held = self.inside.iter().filter(|held| **held == name).count();
        if !name.is_empty() && held > 1 {
            return Err(anyhow!("`{name}` holds itself"));
        }
        if self.inside.len() >= DEEPEST {
            return Err(anyhow!("it is deeper than {DEEPEST} types"));
        }
        self.inside.push(name);
        let value = self.inner(ty, on, route, rules);
        self.inside.pop();
        value
    }

    fn inner(
        &mut self,
        ty: &'a AnyType,
        on: bool,
        route: &mut std::slice::Iter<'_, usize>,
        rules: &[Takes],
    ) -> Result<Value> {
        let schema = self.schema;
        let resolve = |ty: &'a AnyType| schema.resolve(ty).map_err(|e| anyhow!("{e}"));
        Ok(match &resolve(ty)?.value {
            AnyValue::Custom(custom) if custom.id == "hex" => {
                // (3 bytes where the place is, none off the way to it, or
                // what the count of the place and its member's rule take.)
                let some = if on { 3 } else { 0 };
                let count = match &resolve(&custom.r#type)?.value {
                    AnyValue::Array(array) => array.len,
                    AnyValue::BoundedList(list) => list.maxCount.min(some),
                    _ => some,
                };
                let count = rules.iter().fold(count, |count, rule| match *rule {
                    Takes::Exactly(exactly) => exactly,
                    Takes::AtMost(most) => count.min(most),
                    Takes::AtLeast(least) => count.max(least),
                });
                self.made += 1;
                self.reached |= on;
                Value::Bytes(vec![0xB5; count as usize])
            }
            AnyValue::Custom(custom) => match custom.id.as_str() {
                "bool" => Value::Bool(false),
                "string" | "utf8" => Value::String(String::new()),
                "json" => Value::String("null".to_string()),
                "bitvector" | "bitlist" | "unknown" => {
                    return Err(anyhow!("a `{}` has no JSON", custom.id))
                }
                // (A map, a set, a box, a time, a type of the app's own: by
                // what is inside it.)
                _ => self.value(&custom.r#type, on, route, rules)?,
            },
            AnyValue::Nested(nested) => self.value(&nested.r#type, on, route, &[])?,
            AnyValue::Option(_) if !on => Value::Optional(None),
            AnyValue::Option(inner) => Value::Optional(Some(Box::new(self.value(
                &inner.r#type,
                on,
                route,
                rules,
            )?))),
            AnyValue::List(_) | AnyValue::BoundedList(_) if !on => Value::Sequence(Vec::new()),
            AnyValue::List(List { r#type }) | AnyValue::BoundedList(BoundedList { r#type, .. }) => {
                Value::Sequence(vec![self.value(r#type, on, route, &[])?])
            }
            AnyValue::Array(Array { r#type, len }) => {
                // (Every element alike, each by the same choices.)
                let mut rest = route.clone();
                let mut elements = Vec::new();
                for _ in 0..*len {
                    rest = route.clone();
                    elements.push(self.value(r#type, on, &mut rest, &[])?);
                }
                *route = rest;
                Value::Sequence(elements)
            }
            AnyValue::Struct(Struct { members, .. }) | AnyValue::Object(Object { members, .. }) => {
                let chosen = if on { route.next().copied() } else { None };
                let mut fields = Vec::with_capacity(members.len());
                for (n, member) in members.iter().enumerate() {
                    let rules = match holds_bytes(schema, &member.r#type) {
                        true => member_rules(member),
                        false => Vec::new(),
                    };
                    let value = self.value(&member.r#type, chosen == Some(n), route, &rules)?;
                    fields.push((member.name.clone(), value));
                }
                Value::Record(fields)
            }
            AnyValue::Tuple(tuple) => {
                let chosen = if on { route.next().copied() } else { None };
                let mut items = Vec::with_capacity(tuple.members.len());
                for (n, member) in tuple.members.iter().enumerate() {
                    items.push(self.value(member, chosen == Some(n), route, &[])?);
                }
                Value::Sequence(items)
            }
            AnyValue::Variant(variant) if on => {
                let selector = route.next().copied().unwrap_or_default();
                let member = variant
                    .members
                    .get(selector)
                    .ok_or_else(|| anyhow!("a variant has no such alternative"))?;
                Value::Variant {
                    selector,
                    value: Box::new(self.value(&member.r#type, on, route, &[])?),
                }
            }
            AnyValue::Variant(variant) => {
                // (The first alternative that has a least value: one that
                // holds the type it is in has none.)
                let before = self.made;
                let mut least = None;
                for (selector, member) in variant.members.iter().enumerate() {
                    if let Ok(value) = self.value(&member.r#type, false, route, &[]) {
                        least = Some(Value::Variant {
                            selector,
                            value: Box::new(value),
                        });
                        break;
                    }
                    self.made = before;
                }
                least.ok_or_else(|| anyhow!("no alternative of a variant has a least value"))?
            }
            // (A number of 256 bits is 32 bytes, and no byte value.)
            AnyValue::Int(int) if int.bits == 256 && !int.isSigned => Value::Bytes(vec![0; 32]),
            AnyValue::Int(int) if int.isSigned => Value::Signed(0),
            AnyValue::Int(_) => Value::Unsigned(0),
            AnyValue::Float(float) if float.exp == 8 => Value::Float32(0.0),
            AnyValue::Float(_) => Value::Float64(0.0),
            AnyValue::Enum(named) => self.value(&named.r#type, false, route, &[])?,
            AnyValue::Resource(resource) => {
                return Err(anyhow!("a resource (`{}`) has no value", resource.name))
            }
            AnyValue::Type(_) => return Err(anyhow!("a type the schema does not have")),
        })
    }
}

/// `what` (a result, an event) and the place `path` in it, as it is said.
fn said(what: &str, path: &str) -> String {
    match path {
        "" => what.to_string(),
        path => format!("{what}: {path}"),
    }
}

impl Reflect {
    /// What goes out to a page: every method's result and every event's
    /// arguments, with what each is called.
    fn out(&self) -> Vec<(String, &AnyType)> {
        let mut out = Vec::new();
        for interface in &self.schema.interfaces {
            let events = interface.name.ends_with(".events");
            for func in &interface.funcs {
                if events {
                    let arguments = format!("{}.{}", interface.name, func.name);
                    if let Some(ty) = self.schema.get(&arguments) {
                        out.push((format!("the event {}", func.name), ty));
                    }
                } else if let Some(result) = &func.result {
                    out.push((format!("the result of {}", func.name), &**result));
                }
            }
        }
        out
    }

    /// EVERY BYTES PLACE OF WHAT GOES OUT TO A PAGE, by the schema: of
    /// every method's result and of every event's arguments, each as
    /// `the result of app_list: [].id` or `the event sent: v.key` (by
    /// member and alternative `.name`, item of a tuple `[0]`, element of a
    /// list `[]`; a result that is bytes itself is `the result of read`).
    pub fn bytes_places(&self) -> Vec<String> {
        let mut found = Vec::new();
        for (what, ty) in self.out() {
            for place in places(&self.schema, ty) {
                found.push(said(&what, &place.path));
            }
        }
        found
    }

    /// THE BYTES PLACES THAT WOULD REACH A PAGE AS TEXT WHEN IT TAKES BYTE
    /// VALUES IN KIND: none, as it must be. Each place of `bytes_places` is
    /// tried with a value that has bytes there, written as it is for such
    /// a page. A place is said here, with why, when a byte value of that
    /// value did not come beside the JSON, when one is not named in the
    /// JSON by its marker, and when the place could not be tried.
    pub fn bytes_left_in_text(&self) -> Vec<String> {
        let mut left = Vec::new();
        for (what, ty) in self.out() {
            for place in places(&self.schema, ty) {
                if let Err(why) = self.tried(ty, &place) {
                    left.push(format!("{}: {why:#}", said(&what, &place.path)));
                }
            }
        }
        left
    }

    /// That every byte value of a value of `ty` that has bytes at `place`
    /// comes beside its JSON, and is named there once by its marker.
    fn tried(&self, ty: &AnyType, place: &Place) -> Result<()> {
        let mut made = Made {
            schema: &self.schema,
            inside: Vec::new(),
            made: 0,
            reached: false,
        };
        let value = made
            .value(ty, true, &mut place.route.iter(), &[])
            .map_err(|e| anyhow!("no value was made to try it with: {e}"))?;
        if !made.reached {
            return Err(anyhow!("the value made to try it with has no bytes there"));
        }
        let body = encode::<Pssz>(&self.schema, ty, &value)
            .map_err(|e| anyhow!("the value made to try it with is not packed: {e}"))?;
        let out = self
            .json_beside(ty, &body)
            .map_err(|e| anyhow!("the value made to try it with is not written: {e}"))?;
        if out.bytes.len() != made.made {
            return Err(anyhow!(
                "of the byte values of a value that has bytes there, {} of {} came beside its JSON",
                out.bytes.len(),
                made.made
            ));
        }
        for n in 0..made.made {
            let marker = format!("\"{}{n:08X}\"", out.marker);
            let named = out.json.matches(&marker).count();
            if named != 1 {
                return Err(anyhow!(
                    "the byte value {n} of a value that has bytes there is named by its marker {named} times in its JSON"
                ));
            }
        }
        Ok(())
    }
}
