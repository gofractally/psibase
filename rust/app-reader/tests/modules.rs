//! `[module.NAME]`: a wasm for the page. It is built from source of the
//! app, at `modules/NAME/` unless `source` says another place, or it is
//! a file that is not built here, named by its handle. It becomes
//! `site/NAME.wasm` and is nobody's code.

use app_reader::{read, App, Language, Made, Origin};

const FILES: [&str; 9] = [
    "modules/miner/Cargo.toml",
    "modules/miner/src/lib.rs",
    "modules/hash/b.cpp",
    "modules/hash/a.cpp",
    "wasm/gate/gate.cpp",
    "service/a.cpp",
    "libraries/tally/src/t.c",
    "site/index.html",
    "notes.md",
];

/// The handle of a file of one chunk.
const HANDLE: &str = "bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu";

/// The one text the reader asks for: the crate file of the Rust module.
fn text_of(file: &str) -> Option<Vec<u8>> {
    match file {
        "modules/miner/Cargo.toml" => Some(b"[package]\nname = \"powerplay-miner\"\n".to_vec()),
        other => panic!("the reader asked for the text of {other}"),
    }
}

fn taken(description: &str) -> App {
    read(description.as_bytes(), FILES, &text_of).unwrap_or_else(|fault| panic!("{fault}"))
}

fn refused(description: &str) -> String {
    match read(description.as_bytes(), FILES, &text_of) {
        Ok(app) => panic!("read without a fault:\n{}", app_reader::plan(&app)),
        Err(fault) => fault.to_string(),
    }
}

/// An app with a service and pages, and these lines after them: the
/// first of them is line 4.
fn with(lines: &str) -> String {
    format!("account = \"pwp\"\n[service]\n[pages]\n{lines}")
}

const NOBODYS: &str = "(nobody's code: no schema, and psibase.json does not name it)";

/// A MODULE IS BUILT FROM ITS PLACE, in the language its place says, as
/// every part is: a crate, or `.cpp` files, which take `uses` and
/// `stack-size`. The modules are in the order of their names. Each
/// becomes `site/<name>.wasm`; it is no part that is set as code, and
/// `psibase.json` does not name it.
#[test]
fn a_module_is_built_from_its_place() {
    let app = taken(&with(
        "[module.miner]\n[module.hash]\nuses = [\"tally\"]\nstack-size = 65536\n[module.gate]\nsource = \"wasm/gate\"\n",
    ));
    let cpp = |sources: &[&str]| Language::Cpp {
        sources: sources.iter().map(|s| s.to_string()).collect(),
    };
    let modules: Vec<(&str, String, &Made)> = app
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module.file(), &module.made))
        .collect();
    assert_eq!(
        modules,
        [
            (
                "gate",
                "site/gate.wasm".to_string(),
                &Made::Built {
                    source: "wasm/gate".to_string(),
                    language: cpp(&["wasm/gate/gate.cpp"]),
                    uses: Vec::new(),
                    stack_size: None,
                    own_headers: None,
                }
            ),
            (
                "hash",
                "site/hash.wasm".to_string(),
                &Made::Built {
                    source: "modules/hash".to_string(),
                    language: cpp(&["modules/hash/a.cpp", "modules/hash/b.cpp"]),
                    uses: vec!["tally".to_string()],
                    stack_size: Some(65536),
                    own_headers: None,
                }
            ),
            (
                "miner",
                "site/miner.wasm".to_string(),
                &Made::Built {
                    source: "modules/miner".to_string(),
                    language: Language::Rust {
                        package: "powerplay-miner".to_string()
                    },
                    uses: Vec::new(),
                    stack_size: None,
                    own_headers: None,
                }
            ),
        ]
    );
    // the parts and the code are what they were
    assert_eq!(app.units.len(), 1);
    assert_eq!(app.code(), [("server/pwp.wasm".to_string(), String::new())]);
    let manifest = app_reader::manifest(&app);
    assert!(
        !manifest.contains("miner") && !manifest.contains("site/"),
        "{manifest}"
    );
    // the library a module uses is compiled into it
    assert_eq!(app.libraries.len(), 1);
    assert_eq!(
        (
            &app.libraries[0].origin,
            app.libraries[0].used_by.len(),
            &app.libraries[0].used_by_modules
        ),
        (
            &Origin::Project {
                folder: "libraries/tally".to_string()
            },
            0,
            &vec!["hash".to_string()]
        )
    );

    let plan = app_reader::plan(&app);
    for lines in [
        format!("module    gate: C++: wasm/gate/gate.cpp\n          becomes site/gate.wasm {NOBODYS}\n"),
        format!("module    hash: C++: modules/hash/a.cpp, modules/hash/b.cpp\n          uses: tally\n          stack: 65536 bytes\n          becomes site/hash.wasm {NOBODYS}\n"),
        format!("module    miner: Rust: the crate powerplay-miner, in modules/miner/\n          becomes site/miner.wasm {NOBODYS}\n"),
        "          compiled into: module.hash\n".to_string(),
        "a build   stops before the folder is made where:\n".to_string(),
        "          a compiled file (.wasm) is among the source of the pages (site/): build it as [module.NAME], or name it by its handle\n".to_string(),
        "          the pages hold a file of the name a module becomes (site/gate.wasm, site/hash.wasm, site/miner.wasm)\n".to_string(),
    ] {
        assert!(plan.contains(&lines), "the plan has no lines {lines:?}:\n{plan}");
    }

    // an app with pages and a module, and no code, has no account
    let pages_and_module = taken("[pages]\n[module.gate]\nsource = \"wasm/gate\"\n");
    assert_eq!(
        (pages_and_module.account, pages_and_module.modules.len()),
        (None, 1)
    );
}

/// A MODULE THAT IS NOT BUILT HERE IS NAMED BY ITS HANDLE, as a library's
/// archive is, with locations if wished. In the plan it is a file to
/// carry as `site/<name>.wasm`, not a part to build.
#[test]
fn a_module_that_is_not_built_is_named_by_its_handle() {
    let app = taken(&with(&format!(
        "[module.wallet]\nlocations = [\"https://example.invalid/wallet.wasm\"]\nhandle = \"{HANDLE}\"\n"
    )));
    assert_eq!(
        app.modules[0].made,
        Made::Carried {
            handle: HANDLE.to_string(),
            locations: vec!["https://example.invalid/wallet.wasm".to_string()],
        }
    );
    assert_eq!(app.modules[0].file(), "site/wallet.wasm");
    let plan = app_reader::plan(&app);
    assert!(
        plan.contains(&format!(
            "module    wallet: not built here: the file {HANDLE}\n          to be had from https://example.invalid/wallet.wasm\n          carried as site/wallet.wasm {NOBODYS}\n"
        )),
        "{plan}"
    );
    // (a folder at the usual place does not make it one that is built)
    let app = taken(&with(&format!("[module.miner]\nhandle = \"{HANDLE}\"\n")));
    assert_eq!(
        app.modules[0].made,
        Made::Carried {
            handle: HANDLE.to_string(),
            locations: Vec::new(),
        }
    );

    // the handle is held to the shape of one, the locations to a list
    assert_eq!(
        refused(&with("[module.wallet]\nhandle = \"main\"\n")),
        "app.toml line 5: [module.wallet] handle is a handle of the file store, as `psibase files id` prints one: 59 characters that begin with bafkrei or bafybei; `main` is not one"
    );
    assert_eq!(
        refused(&with(&format!(
            "[module.wallet]\nhandle = \"{HANDLE}\"\nlocations = \"https://example.invalid/wallet.wasm\"\n"
        ))),
        "app.toml line 6: [module.wallet] locations is a list of texts in quotes: [\"one\", \"two\"]"
    );
    // what is for a module that is built is not written of one that is not
    for (key, written) in [("uses", "[\"tally\"]"), ("stack-size", "65536")] {
        assert_eq!(
            refused(&with(&format!(
                "[module.wallet]\n{key} = {written}\nhandle = \"{HANDLE}\"\n"
            ))),
            format!("app.toml line 5: [module.wallet] is named by its handle, a file that is not built here, so `{key}` is not written: it is for a module built from C++ source of the app")
        );
    }
    // and locations are of a handle
    assert_eq!(
        refused(&with(
            "[module.gate]\nsource = \"wasm/gate\"\nlocations = [\"https://example.invalid/gate.wasm\"]\n"
        )),
        "app.toml line 6: [module.gate] has `locations` and no `handle`: locations say where the file that a handle names is to be had"
    );
}

/// ONE WAY OR THE OTHER, NOT BOTH: the refusal says the two ways there
/// are, at the line of the key that is written second.
#[test]
fn a_module_is_built_or_named_by_its_handle_not_both() {
    let said = "[module.gate] has both `source` and `handle`. There are two ways to have a module: it is built from source of the app (`source`, or its usual place modules/gate/), or it is a file that is not built here, named by its handle (`handle`, and `locations` if wished). Take one of the two out";
    assert_eq!(
        refused(&with(&format!(
            "[module.gate]\nsource = \"wasm/gate\"\nhandle = \"{HANDLE}\"\n"
        ))),
        format!("app.toml line 6: {said}")
    );
    assert_eq!(
        refused(&with(&format!(
            "[module.gate]\nhandle = \"{HANDLE}\"\nlocations = []\nsource = \"wasm/gate\"\n"
        ))),
        format!("app.toml line 7: {said}")
    );
}

/// With neither key the module is at its usual place, and where that is
/// not there the refusal is the one every part gets.
#[test]
fn a_module_that_is_nowhere() {
    assert_eq!(
        refused(&with("[module.nowhere]\n")),
        "app.toml line 4: [module.nowhere] has no `source`, and its usual place `modules/nowhere/` does not exist. Make the folder, name another with source = \"...\", or take [module.nowhere] out"
    );
    assert_eq!(
        refused(&with("[module.gate]\nsource = \"wasm/none\"\n")),
        "app.toml line 5: [module.gate] names `wasm/none`, which does not exist. The usual place is `modules/gate/`"
    );
    // a place with nothing to build in it
    assert!(refused(&with("[module.gate]\nsource = \"site\"\n"))
        .starts_with("app.toml line 5: [module.gate] "));
}

/// A module becomes a file of the site: an app with none has no place
/// for it.
#[test]
fn a_module_with_no_pages_is_refused() {
    assert_eq!(
        refused("account = \"pwp\"\n[service]\n# the miner\n[module.miner]\n[module.gate]\nsource = \"wasm/gate\"\n"),
        "app.toml line 4: [module.miner] becomes a file of the site, and the app has no [pages]"
    );
}

/// A module's name is part of a file's name.
#[test]
fn a_modules_name_is_part_of_a_files_name() {
    for name in ["Miner 2", "miner_2", "-miner", "miner-", "", "a.b", "a/b"] {
        assert_eq!(
            refused(&with(&format!("[module.\"{name}\"]\n"))),
            format!("app.toml line 4: [module.{name}] is not a module's name: small letters, digits and hyphens, not beginning or ending with a hyphen (it becomes site/<name>.wasm)")
        );
    }
    assert_eq!(
        refused(&with("module = \"miner\"\n")),
        "app.toml line 4: [pages] has no key `module`. Its keys are: entry, source, single-page, and the tables [pages.policy] and [pages.scripts]"
    );
    assert_eq!(
        refused("module = \"miner\"\n[pages]\n"),
        "app.toml line 1: a module is a table with its name: [module.NAME]"
    );
    assert_eq!(
        refused("module.miner = 5\n[pages]\n"),
        "app.toml line 1: `module.miner` is a table: write [module.miner] on a line of its own, and its keys under it"
    );
}

/// What holds for a part holds for a module that is built: a crate says
/// its libraries and its stack itself, no source is built into two
/// things, and a key that is not known is refused.
#[test]
fn a_module_that_is_built_is_held_as_a_part_is() {
    assert_eq!(
        refused(&with("[module.miner]\nuses = [\"tally\"]\n")),
        "app.toml line 5: [module.miner] is a Rust crate (modules/miner/Cargo.toml), so `uses` is not written here: its libraries are the crates in its Cargo.toml"
    );
    assert_eq!(
        refused(&with("[module.miner]\nstack-size = 65536\n")),
        "app.toml line 5: [module.miner] is a Rust crate, so `stack-size` is not written here: it is said once, in modules/miner/Cargo.toml, under [package.metadata.psibase]"
    );
    assert_eq!(
        refused(&with("[module.hash]\nstack-size = \"big\"\n")),
        "app.toml line 5: [module.hash] stack-size is a number of bytes: stack-size = 32768"
    );
    assert_eq!(
        refused(&with("[module.again]\nsource = \"service\"\n")),
        "app.toml line 4: [module.again] would build `service/a.cpp`, which [service] builds too. Name one .cpp file for each part, or give each a folder of its own"
    );
    assert_eq!(
        refused(&with("[module.miner]\n[module.second]\nsource = \"modules/miner\"\n")),
        "app.toml line 5: [module.second] names `modules/miner`, which is [module.miner] already: one crate is one part"
    );
    assert_eq!(
        refused(&with("[module.hash]\nuses = [\"none\"]\n")),
        "app.toml line 5: [module.hash] uses `none`, and there is no folder `libraries/none/` and no table [lib.none]. A library of your own goes in that folder; an outside one gets the table, with the handle of its archive"
    );
    assert_eq!(
        refused(&with("[module.hash]\nexports = [\"mine\"]\n")),
        "app.toml line 5: [module.hash] has no key `exports`. A module's keys are: source, uses, stack-size where it is built from source of the app; handle, locations where it is not built here"
    );
}
