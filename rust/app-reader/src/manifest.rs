//! `psibase.json`, as the build writes it from the description
//! (`packages/user/Ipfs/APP.md`, "psibase.json"). Nobody writes it by hand.
//!
//! The bytes matter: the file is in the folder, so they are part of the
//! folder's id. The layout is fixed: four spaces a level, the members in
//! the order account, code, site, dependencies, one line break at the end.

use crate::App;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// A value of the manifest: a text, yes or no, or members in order.
enum Json {
    Text(String),
    Bool(bool),
    Object(Vec<(String, Json)>),
}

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
    let mut out = String::new();
    write(&Json::Object(members), 0, &mut out);
    out.push('\n');
    out
}

fn write(value: &Json, depth: usize, out: &mut String) {
    match value {
        Json::Text(text) => quoted(text, out),
        Json::Bool(yes) => out.push_str(if *yes { "true" } else { "false" }),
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
