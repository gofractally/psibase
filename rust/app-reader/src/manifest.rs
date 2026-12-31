//! `psibase.json`, as the build writes it from the description
//! (`packages/user/Ipfs/APP.md`, "psibase.json"). Nobody writes it by hand.
//!
//! The bytes matter: the file is in the folder, so they are part of the
//! folder's id. The layout is fixed: four spaces a level, the members in
//! the order account, code, site, dependencies, install, one line break at
//! the end. A member is written only where the app has what it says.

use crate::{App, Argument, Step};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// A value of the manifest: a text, a whole number, yes or no, a list, or
/// members in order.
enum Json {
    Text(String),
    Whole(i64),
    Bool(bool),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// How many levels in a step stands: the manifest, its `install`.
const STEP_LEVEL: usize = 2;

/// The manifest of `app`.
pub fn manifest(app: &App) -> String {
    let mut members = Vec::new();
    if let Some(account) = &app.account {
        members.push(("account".to_string(), Json::Text(account.clone())));
    }
    let code = app.code();
    if !code.is_empty() {
        members.push((
            "code".to_string(),
            Json::Object(
                code.into_iter()
                    .map(|(file, account)| (file, Json::Text(account)))
                    .collect(),
            ),
        ));
    }
    if let Some(pages) = &app.pages {
        members.push((
            "site".to_string(),
            Json::Object(vec![
                ("single-page".to_string(), Json::Bool(pages.single_page)),
                (
                    "content-policy".to_string(),
                    Json::Text(pages.policy.clone()),
                ),
            ]),
        ));
    }
    if !app.dependencies.is_empty() {
        members.push((
            "dependencies".to_string(),
            Json::Object(
                app.dependencies
                    .iter()
                    .map(|dependency| {
                        (
                            dependency.account.clone(),
                            Json::Object(vec![(
                                "reason".to_string(),
                                Json::Text(dependency.reason.clone()),
                            )]),
                        )
                    })
                    .collect(),
            ),
        ));
    }
    if !app.install.is_empty() {
        members.push((
            "install".to_string(),
            Json::List(app.install.iter().map(said).collect()),
        ));
    }
    let mut out = String::new();
    write(&Json::Object(members), 0, &mut out);
    out.push('\n');
    out
}

/// How many bytes `step` comes to as the manifest says it, from its
/// opening brace to its closing one.
pub(crate) fn step_bytes(step: &Step) -> usize {
    let mut out = String::new();
    write(&said(step), STEP_LEVEL, &mut out);
    out.len()
}

fn said(step: &Step) -> Json {
    let mut members = vec![
        ("service".to_string(), Json::Text(step.service.clone())),
        ("method".to_string(), Json::Text(step.method.clone())),
    ];
    if !step.arguments.is_empty() {
        members.push(("arguments".to_string(), table(&step.arguments)));
    }
    Json::Object(members)
}

fn table(members: &[(String, Argument)]) -> Json {
    Json::Object(
        members
            .iter()
            .map(|(name, value)| (name.clone(), argument(value)))
            .collect(),
    )
}

fn argument(value: &Argument) -> Json {
    match value {
        Argument::Text(text) => Json::Text(text.clone()),
        Argument::Whole(whole) => Json::Whole(*whole),
        Argument::Bool(yes) => Json::Bool(*yes),
        Argument::List(values) => Json::List(values.iter().map(argument).collect()),
        Argument::Table(members) => table(members),
    }
}

fn write(value: &Json, depth: usize, out: &mut String) {
    match value {
        Json::Text(text) => quoted(text, out),
        Json::Whole(whole) => out.push_str(&whole.to_string()),
        Json::Bool(yes) => out.push_str(if *yes { "true" } else { "false" }),
        Json::List(values) if values.is_empty() => out.push_str("[]"),
        Json::List(values) => {
            out.push_str("[\n");
            for (at, value) in values.iter().enumerate() {
                out.push_str(&"    ".repeat(depth + 1));
                write(value, depth + 1, out);
                out.push_str(if at + 1 < values.len() { ",\n" } else { "\n" });
            }
            out.push_str(&"    ".repeat(depth));
            out.push(']');
        }
        Json::Object(members) if members.is_empty() => out.push_str("{}"),
        Json::Object(members) => {
            out.push_str("{\n");
            for (at, (name, member)) in members.iter().enumerate() {
                out.push_str(&"    ".repeat(depth + 1));
                quoted(name, out);
                out.push_str(": ");
                write(member, depth + 1, out);
                out.push_str(if at + 1 < members.len() { ",\n" } else { "\n" });
            }
            out.push_str(&"    ".repeat(depth));
            out.push('}');
        }
    }
}

fn quoted(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
