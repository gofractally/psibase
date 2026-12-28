//! The reader is given a project as data, and has no folder to look
//! into: the bytes of the project's `app.toml`, the names of its files,
//! and the text of a file it asks for by name. No test here makes a
//! folder or a file.

use app_reader::{read, App, Fault, Language, Origin, Role};
use std::cell::RefCell;

/// The text of no file: for a project with no Rust part, of which the
/// reader asks for none.
fn no_text(file: &str) -> Option<Vec<u8>> {
    panic!("the reader asked for the text of {file}")
}

const SHOP: &str = "\
account = \"shop\"
[query]
source = \"src/\"
uses = [\"tally\"]
stack-size = 32768
[service]
source = \"svc\"
[pages]
single-page = true
";

/// The names of a project's files, as a listing of its folder gives
/// them: files only, by their path from the folder.
const SHOP_FILES: [&str; 13] = [
    "app.toml",
    "svc/s.cpp",
    "src/Q.cpp",
    "src/z.cpp",
    "src/a/f.cpp",
    "src/.skip/m.cpp",
    "src/.n.cpp",
    "src/notes.md",
    "include/shop/a.hpp",
    "libraries/tally/src/tally.cpp",
    "site/index.html",
    "profile.json",
    "appstore/img/icon.svg",
];

fn cpp(sources: &[&str]) -> Language {
    Language::Cpp {
        sources: sources.iter().map(|s| s.to_string()).collect(),
    }
}

fn shop(names: &[&str]) -> App {
    read(SHOP.as_bytes(), names.iter().copied(), &no_text).unwrap_or_else(|fault| panic!("{fault}"))
}

/// THE WHOLE PLAN COMES FROM NAMES: which parts there are and what each
/// is written in, every `.cpp` file of a part's folder in one order with
/// hidden names passed over, the project's own headers and its own
/// library, the pages' folder, what is carried as it is, and the
/// manifest.
#[test]
fn a_project_is_planned_from_the_names_of_its_files() {
    let app = shop(&SHOP_FILES);
    let parts: Vec<(Role, &str, &Language)> = app
        .units
        .iter()
        .map(|u| (u.role, u.source.as_str(), &u.language))
        .collect();
    assert_eq!(
        parts,
        vec![
            (Role::Service, "svc", &cpp(&["svc/s.cpp"])),
            (
                Role::Query,
                "src",
                &cpp(&["src/Q.cpp", "src/a/f.cpp", "src/z.cpp"])
            ),
        ]
    );
    assert_eq!(app.units[1].own_headers.as_deref(), Some("include"));
    assert_eq!(app.units[1].stack_size, Some(32768));
    assert_eq!(app.libraries.len(), 1);
    assert_eq!(
        app.libraries[0].origin,
        Origin::Project {
            folder: "libraries/tally".to_string()
        }
    );
    assert_eq!(app.libraries[0].used_by, [Role::Query]);
    assert!(app.pages.as_ref().unwrap().single_page);
    assert_eq!(app.carried, ["profile.json", "appstore"]);
    assert!(app_reader::manifest(&app).starts_with(
        "{\n    \"account\": \"shop\",\n    \"code\": {\n        \"server/shop.wasm\": \"\",\n        \"server/shop-query.wasm\": \"+1\"\n    },\n"
    ));
    assert!(app_reader::plan(&app).contains("query     C++: src/Q.cpp, src/a/f.cpp, src/z.cpp\n"));
}

/// The names are a set: the order they are given in changes nothing.
#[test]
fn the_order_the_names_are_given_in_changes_nothing() {
    let mut turned = SHOP_FILES;
    turned.reverse();
    assert_eq!(shop(&turned), shop(&SHOP_FILES));
}

/// A FOLDER IS THERE WHEN A FILE IS BELOW IT, and only then: no folder
/// is named, so the reader is told of none that is empty.
#[test]
fn a_folder_is_there_when_a_file_is_below_it() {
    let said = |names: &[&str]| {
        read(
            b"account = \"x\"\n[service]\n",
            names.iter().copied(),
            &no_text,
        )
        .map(|app| app.units[0].language.clone())
        .map_err(|fault| fault.to_string())
    };
    assert_eq!(
        said(&["app.toml", "services/x.cpp"]).unwrap_err(),
        "app.toml line 2: [service] has no `source`, and its usual place `service/` does not exist. Make the folder, name another with source = \"...\", or take [service] out"
    );
    // (a file of that name is not the folder)
    assert_eq!(
        said(&["app.toml", "service"]).unwrap_err(),
        "app.toml line 2: [service] has no `source`, and its usual place `service/` does not exist. Make the folder, name another with source = \"...\", or take [service] out"
    );
    assert_eq!(
        said(&["app.toml", "service/deep/x.cpp"]).unwrap(),
        cpp(&["service/deep/x.cpp"])
    );
}

/// A RUST PART'S CRATE IS NAMED BY THE TEXT OF ITS `Cargo.toml`, which
/// the reader asks for by the file's name. It asks for that one file and
/// for no other.
#[test]
fn a_rust_part_is_named_by_the_text_the_reader_asks_for() {
    let asked: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let text_of = |file: &str| {
        asked.borrow_mut().push(file.to_string());
        match file {
            "svc/Cargo.toml" => Some(b"[package]\nname = \"x-service\"\n".to_vec()),
            _ => None,
        }
    };
    let app = read(
        b"account = \"x\"\n[service]\nsource = \"svc\"\n[pages]\n",
        [
            "app.toml",
            "svc/Cargo.toml",
            "svc/src/lib.rs",
            "svc/x.cpp",
            "other/Cargo.toml",
            "site/index.html",
        ],
        &text_of,
    )
    .unwrap_or_else(|fault| panic!("{fault}"));
    assert_eq!(
        app.units[0].language,
        Language::Rust {
            package: "x-service".to_string()
        }
    );
    assert_eq!(*asked.borrow(), ["svc/Cargo.toml"]);

    // The text names no crate, or is not given: the fault is of the
    // part's line.
    for text in [Some(&b"[workspace]\nmembers = [\"a\"]\n"[..]), None] {
        let fault = read(
            b"account = \"x\"\n[service]\n",
            ["service/Cargo.toml"],
            &|_| text.map(<[u8]>::to_vec),
        )
        .unwrap_err();
        assert_eq!(
            fault,
            Fault {
                line: Some(2),
                text: "service/Cargo.toml names no crate (it has no [package] name): a part is one crate, not a workspace of several".to_string()
            }
        );
    }
}

/// A place is taken as the path the files are named by, however it is
/// written: with a stroke after it, or with names that are `.`. The
/// project's own folder is `.`.
#[test]
fn a_place_is_the_path_the_files_are_named_by() {
    let source_of = |place: &str, names: &[&str]| {
        let description = format!("account = \"x\"\n[service]\nsource = \"{place}\"\n");
        read(description.as_bytes(), names.iter().copied(), &no_text)
            .map(|app| (app.units[0].source.clone(), app.units[0].language.clone()))
            .map_err(|fault| fault.to_string())
    };
    let names = ["a/b/x.cpp", "top.cpp", "a/.hidden/y.cpp"];
    for place in ["a/b", "a/b/", "./a/b", "a/./b/.", "./a/./b//"] {
        assert_eq!(
            source_of(place, &names).unwrap(),
            ("a/b".to_string(), cpp(&["a/b/x.cpp"])),
            "{place}"
        );
    }
    assert_eq!(
        source_of(".", &names).unwrap(),
        (".".to_string(), cpp(&["a/b/x.cpp", "top.cpp"]))
    );
    assert_eq!(
        source_of("./top.cpp", &names).unwrap(),
        ("top.cpp".to_string(), cpp(&["top.cpp"]))
    );
    // (a path with the other stroke in it is no path of a project)
    assert_eq!(
        source_of("a\\\\b", &names).unwrap_err(),
        "app.toml line 3: [service] source is a place inside the app's own folder, written from that folder; `a\\b` is not"
    );
}

/// A name that is not a path from the project's folder is refused: the
/// fault is of no line of the description.
#[test]
fn a_name_that_is_no_path_from_the_projects_folder_is_refused() {
    for name in [
        "../x.cpp",
        "/x.cpp",
        "a//x.cpp",
        "./x.cpp",
        "a/./x.cpp",
        "a\\x.cpp",
        "a/",
        "",
    ] {
        let fault = read(b"[pages]\n", ["site/index.html", name], &no_text).unwrap_err();
        assert_eq!(fault.line, None, "{name}");
        assert_eq!(
            fault.to_string(),
            format!("app.toml: the project's files were given with the name `{name}`, which is not a path from the project's folder: names with `/` between them, none of them empty, `.` or `..`"),
        );
    }
}

/// The description is bytes. Bytes that are not UTF-8 text are refused,
/// with the line the first of them is on.
#[test]
fn a_description_that_is_not_text_is_refused_with_its_line() {
    let fault = read(b"[pages]\n# caf\xe9\n", ["site/index.html"], &no_text).unwrap_err();
    assert_eq!(
        fault,
        Fault {
            line: Some(2),
            text: "it is not UTF-8 text".to_string()
        }
    );
    assert_eq!(fault.to_string(), "app.toml line 2: it is not UTF-8 text");
}

/// NOTHING OF THE STANDARD LIBRARY IS NAMED BY THE READER. The crate is
/// built without it, so a line that opens a file, runs a program or
/// reads the environment or the clock does not compile; what could bring
/// it back is one line, which no file of the crate has. (Every file of
/// the crate is here: a `mod` line names each.)
#[test]
fn nothing_of_the_standard_library_is_named() {
    let files = [
        ("lib", include_str!("../src/lib.rs")),
        ("files", include_str!("../src/files.rs")),
        ("manifest", include_str!("../src/manifest.rs")),
        ("plan", include_str!("../src/plan.rs")),
        ("wire", include_str!("../src/wire.rs")),
    ];
    let lib = files[0].1;
    assert!(
        lib.lines().any(|line| line == "#![no_std]"),
        "the crate is built without the standard library"
    );
    for line in lib.lines() {
        let line = line.trim();
        let module = line
            .strip_prefix("pub mod ")
            .or_else(|| line.strip_prefix("mod "))
            .and_then(|rest| rest.strip_suffix(';'));
        if let Some(module) = module {
            assert!(
                files.iter().any(|(name, _)| *name == module),
                "src/{module}.rs is a file of the crate that this test does not read"
            );
        }
    }
    for (name, text) in files {
        for (at, line) in text.lines().enumerate() {
            assert!(
                !line.contains("extern crate std") && !line.contains("std::"),
                "src/{name}.rs line {}: {line}",
                at + 1
            );
        }
    }
}
