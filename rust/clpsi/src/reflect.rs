//! A client plugin without a view: its schema read back from the module,
//! its methods called with JSON arguments, its events printed as JSON.
//!
//! This is what scripts and tests use, and what makes every client plugin
//! usable from a command line the day it exists.

use crate::driver::Driver;
use anyhow::{anyhow, bail, Context, Result};
use psibase_client_plugin::envelope::{view_address, ERROR};
use psio::json::Json;
use psio::pssz::schema_ir::{AnyType, AnyValue, Func, Schema};
use psio::pssz_dynamic::json::{json_to_pssz, pssz_to_json};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// An app's client plugin, started, with its schema.
pub struct Plugin {
    pub service: String,
    pub schema: Schema,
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
        AnyValue::BoundedList(list) => format!("[{}; ≤{}]", type_text(schema, &list.r#type), list.maxCount),
        AnyValue::Array(array) => format!("[{}; {}]", type_text(schema, &array.r#type), array.len),
        AnyValue::Option(option) => format!("{}?", type_text(schema, &option.r#type)),
        AnyValue::Tuple(tuple) => {
            format!("({})", tuple.members.iter().map(|m| type_text(schema, m)).collect::<Vec<_>>().join(", "))
        }
        AnyValue::Custom(custom) if custom.id == "utf8" => "string".to_string(),
        AnyValue::Custom(custom) => custom.id.clone(),
        AnyValue::Nested(nested) => format!("nested {}", type_text(schema, &nested.r#type)),
        AnyValue::Struct(s) => members(schema, &s.members),
        AnyValue::Object(o) => members(schema, &o.members),
        AnyValue::Variant(v) => {
            v.members.iter().map(|m| m.name.clone()).collect::<Vec<_>>().join(" | ")
        }
        AnyValue::Enum(e) => e.members.iter().map(|m| m.name.clone()).collect::<Vec<_>>().join(" | "),
        AnyValue::Resource(r) => r.name.clone(),
    }
}

fn members(schema: &Schema, members: &[psio::pssz::schema_ir::Member]) -> String {
    let list: Vec<String> = members.iter().map(|m| format!("{}: {}", m.name, type_text(schema, &m.r#type))).collect();
    format!("{{ {} }}", list.join(", "))
}

fn signature(schema: &Schema, func: &Func) -> String {
    let params: Vec<String> = func.params.iter().map(|p| format!("{}: {}", p.name, type_text(schema, &p.r#type))).collect();
    match &func.result {
        Some(result) => format!("{}({}) -> {}", func.name, params.join(", "), type_text(schema, result)),
        None => format!("{}({})", func.name, params.join(", ")),
    }
}

/// What `clpsi describe` prints.
pub fn describe(service: &str, schema: &Schema) -> String {
    let mut out = String::new();
    for interface in &schema.interfaces {
        let what = if interface.name.ends_with(".events") { "events of" } else { "methods of" };
        out.push_str(&format!("{what} {}\n", interface.name));
        for func in &interface.funcs {
            out.push_str(&format!("  {}\n", signature(schema, func)));
        }
        out.push('\n');
    }
    let tables: Vec<&psio::pssz::schema_ir::Member> = schema.types.iter().filter(|t| t.name.starts_with("table.")).collect();
    if !tables.is_empty() {
        out.push_str(&format!("tables of {service}\n"));
        for table in tables {
            let row = schema.resolve(&table.r#type).map(|t| type_text(schema, t)).unwrap_or_default();
            out.push_str(&format!("  {} {row}\n", table.name.trim_start_matches("table.")));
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

impl Plugin {
    /// Starts the app's client plugin under the driver's broker.
    pub fn start(driver: &mut Driver, service: &str) -> Result<Plugin> {
        let mut running = driver.apps.plugin(service)?.start()?;
        let schema = running.schema()?;
        schema.check_ir_version().map_err(|e| anyhow!("{service}: its schema: {e}"))?;
        driver.broker.add_plugin(service, Box::new(running));
        // Standing in for the app's view: its events come here.
        driver.broker.listen(service);
        driver.settle();
        Ok(Plugin { service: service.to_string(), schema })
    }

    /// The method or event `name`, and the interface it is of.
    fn func(&self, name: &str, events: bool) -> Option<(&str, &Func)> {
        self.schema
            .interfaces
            .iter()
            .filter(|i| i.name.ends_with(".events") == events)
            .find_map(|i| i.funcs.iter().find(|f| f.name == name).map(|f| (i.name.as_str(), f)))
    }

    fn arguments(&self, interface: &str, method: &str) -> Result<&AnyType> {
        self.schema.get(&format!("{interface}.{method}")).ok_or_else(|| anyhow!("the schema has no arguments for {method}"))
    }

    /// Calls a method with its arguments as JSON (an object by parameter
    /// name, or an array in order) and returns the result as JSON.
    pub async fn call(&self, driver: &mut Driver, method: &str, json: &str, events: &mut VecDeque<String>) -> Result<String> {
        let (interface, func) = self
            .func(method, false)
            .ok_or_else(|| anyhow!("{} has no method `{method}` (see `clpsi describe {}`)", self.service, self.service))?;
        let json = if json.trim().is_empty() { "{}" } else { json };
        let body = json_to_pssz::<Json>(&self.schema, self.arguments(interface, method)?, json.as_bytes())
            .map_err(|e| anyhow!("the arguments of {}: {e}", signature(&self.schema, func)))?;
        let id = driver.broker.request_as(&view_address(&self.service), &self.service, method, body);
        loop {
            driver.settle();
            for message in driver.broker.take_outside() {
                match message.in_reply_to {
                    Some(reply) if reply == id => {
                        if message.method == ERROR {
                            bail!("{}", psio::from_pssz::<String>(&message.body).unwrap_or_else(|_| "failed".into()));
                        }
                        return match &func.result {
                            None => Ok("null".to_string()),
                            Some(result) => {
                                let (text, _) = pssz_to_json::<Json>(&self.schema, result, &message.body)
                                    .map_err(|e| anyhow!("the result of {method}: {e}"))?;
                                Ok(text)
                            }
                        };
                    }
                    Some(_) => {}
                    None => events.push_back(self.event_json(&message.method, &message.body)),
                }
            }
            driver.step(Duration::from_secs(1)).await;
        }
    }

    fn event_json(&self, name: &str, body: &[u8]) -> String {
        let args = self
            .func(name, true)
            .and_then(|(interface, _)| self.arguments(interface, name).ok())
            .and_then(|ty| pssz_to_json::<Json>(&self.schema, ty, body).ok())
            .map(|(text, _)| text)
            .unwrap_or_else(|| "null".to_string());
        format!("{{\"event\":{},\"args\":{args}}}", serde_json::Value::String(name.to_string()))
    }

    /// Waits for an event named `name` (any, if empty), at most `limit`.
    pub async fn wait(&self, driver: &mut Driver, name: &str, limit: Duration, events: &mut VecDeque<String>) -> Result<String> {
        let wanted = format!("{{\"event\":{},", serde_json::Value::String(name.to_string()));
        let end = Instant::now() + limit;
        loop {
            driver.settle();
            for message in driver.broker.take_outside() {
                if message.in_reply_to.is_none() {
                    events.push_back(self.event_json(&message.method, &message.body));
                }
            }
            while let Some(event) = events.pop_front() {
                if name.is_empty() || event.starts_with(&wanted) {
                    return Ok(event);
                }
            }
            let now = Instant::now();
            if now >= end {
                bail!("no event `{name}` in {} s", limit.as_secs());
            }
            driver.step((end - now).min(Duration::from_millis(500))).await;
        }
    }
}

/// `clpsi session`: commands on standard input, a line of JSON out for each.
///
/// ```text
/// call <method> [json]        {"ok": <result>}  or  {"error": "..."}
/// wait <event> [seconds]      {"event": "...", "args": {...}}  or  {"error": "..."}
/// events                      what was emitted and not yet reported, then {"ok": null}
/// ```
pub async fn session(driver: &mut Driver, plugin: &Plugin) -> Result<()> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            match line {
                Ok(line) => {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let mut events = VecDeque::new();
    let error = |e: anyhow::Error| format!("{{\"error\":{}}}", serde_json::Value::String(format!("{e:#}")));
    loop {
        let line = tokio::select! {
            line = rx.recv() => match line { Some(line) => line, None => return Ok(()) },
            _ = driver.step(Duration::from_millis(200)) => continue,
        };
        let line = line.trim();
        let (command, rest) = line.split_once(' ').unwrap_or((line, ""));
        let out = match command {
            "" => continue,
            "call" => {
                let (method, json) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
                match plugin.call(driver, method, json, &mut events).await {
                    Ok(result) => format!("{{\"ok\":{result}}}"),
                    Err(e) => error(e),
                }
            }
            "wait" => {
                let mut parts = rest.split_whitespace();
                let name = parts.next().unwrap_or("");
                let seconds: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(30);
                plugin.wait(driver, name, Duration::from_secs(seconds), &mut events).await.unwrap_or_else(error)
            }
            "events" => {
                for message in driver.broker.take_outside() {
                    if message.in_reply_to.is_none() {
                        events.push_back(plugin.event_json(&message.method, &message.body));
                    }
                }
                for event in events.drain(..) {
                    println!("{event}");
                }
                "{\"ok\":null}".to_string()
            }
            other => error(anyhow!("not a command: {other} (call, wait, events)")),
        };
        println!("{out}");
        use std::io::Write;
        std::io::stdout().flush().context("standard output")?;
    }
}
