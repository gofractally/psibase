//! Every method a client plugin names in its source (`method!("name")`) has
//! a number that gives its name back.
//!
//! WHY IT IS HELD: a send made while acting as a shared account crosses to
//! the dock as names (the role wire), until that wire carries numbers. A
//! method whose name is too long for the compressed code is numbered by a
//! hash, and a hash gives no name back (`#` and 13 letters): such a method
//! could be sent as the person's own account and not as a shared one. So
//! that acting as an account keeps behaving as being it, no plugin in the
//! tree names such a method. THIS TEST GOES when the role wire carries
//! numbers; until then a failure here is answered by a shorter method name,
//! not by an exception in this file.
//!
//! It reads the sources of the plugins in this tree: the files under
//! `packages/` and `examples/`. A method named by a service's own
//! declaration (a wrapper's packed action, a `NAME`) is not a literal and
//! is not read here.

use psibase_client_plugin::MethodNumber;
use std::path::{Path, PathBuf};

/// The names among `names` whose number does not give the name back, or
/// that are no method's name at all.
fn unspelled<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    names
        .into_iter()
        .filter(|name| {
            let number = MethodNumber::from_name(name);
            number.value == 0 || number.is_hashed()
        })
        .collect()
}

/// The text of every `method!("…")` literal in `source`.
fn literals(source: &str) -> Vec<&str> {
    const OPENS: &str = "method!(\"";
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find(OPENS) {
        rest = &rest[at + OPENS.len()..];
        let Some(end) = rest.find('"') else { break };
        found.push(&rest[..end]);
        rest = &rest[end..];
    }
    found
}

/// Every `.rs` file under `folder`, but for what a build or a package
/// manager put there.
fn sources(folder: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if !matches!(&*name, "target" | "node_modules" | "dist" | ".git") {
                sources(&path, into);
            }
        } else if kind.is_file() && name.ends_with(".rs") {
            into.push(path);
        }
    }
}

/// THE FAULT THIS CATCHES: the check below passing because it can tell
/// nothing apart. A name that is numbered by a hash, and text that is no
/// name, are both told; a name that is spelled is not.
#[test]
fn a_hashed_name_and_no_name_are_told_from_a_spelled_one() {
    assert_eq!(
        unspelled(["setCode", "someVeryLongMethodNameThatHashes", "set code"]),
        ["someVeryLongMethodNameThatHashes", "set code"]
    );
    assert_eq!(
        literals(r#"tx.add(method!("open"), a); tx.add( method!("setPath") , b)"#),
        ["open", "setPath"]
    );
}

/// THE FAULT THIS CATCHES: a plugin that names a method whose number is a
/// hash, which a person could then send as their own account and not while
/// acting as a shared one.
#[test]
fn every_method_a_plugin_names_gives_its_name_back() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&root.join("packages"), &mut files);
    sources(&root.join("examples"), &mut files);

    let mut named = 0;
    let mut wrong = Vec::new();
    for file in &files {
        let Ok(source) = std::fs::read_to_string(file) else {
            continue;
        };
        let names = literals(&source);
        named += names.len();
        for name in unspelled(names) {
            wrong.push(format!("{}: method!({name:?})", file.display()));
        }
    }
    // (The plugins of this tree name well over a hundred: none found is a
    // search that looked in the wrong place.)
    assert!(
        named >= 100,
        "only {named} method!() literals found under packages/ and examples/"
    );
    assert!(
        wrong.is_empty(),
        "a method named here has no spelled name: its number is a hash, or the text is no \
         method's name. A send made while acting as a shared account carries names until the \
         role wire carries numbers, so this method could not be sent as a shared account. \
         Give it a name that is spelled.\n{}",
        wrong.join("\n")
    );
}
