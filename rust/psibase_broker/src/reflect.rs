//! A module's schema read back: its methods called with JSON arguments, its
//! results and events as JSON, its interface as text or as TypeScript.
//!
//! This is what lets a tool, a script or a web page use any client plugin
//! with no code written for it, and with no packing of its own.
//!
//! The JSON is psio's interoperable form (I-JSON), the one a web page can
//! read without losing anything: bytes (`Vec<u8>`) are ONE STRING OF HEX
//! DIGITS (upper case when written; either case when read); a 64-bit
//! integer is written as a string of digits (and read as that or as a
//! number that fits 2^53); an absent optional is `null`; arguments are an
//! object by parameter name (or an array in order). A file's content
//! travels the same way: hex, twice its size. What bounds it is the
//! method's own limit (an icon: 32 KiB) and a transaction's size.

use anyhow::{anyhow, Result};
use psio::pssz::schema_ir::{AnyType, AnyValue, Func, Schema};
use psio::pssz_dynamic::json::{json_to_pssz, pssz_to_json};
use psio::IJson as Json;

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

/// A module's interface, by its schema.
pub struct Reflect {
    pub service: String,
    pub schema: Schema,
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
            schema,
        })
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

    /// An event's arguments as JSON; `null` for one the schema does not know.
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
