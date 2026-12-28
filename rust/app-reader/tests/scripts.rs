//! `[pages.scripts]`: the scripts a site has besides the entry's own,
//! each a line: the name it has in the site, and the file it is bundled
//! from.

use app_reader::{read, App, ENTRY_SCRIPT};

const FILES: [&str; 5] = [
    "ui/src/main.ts",
    "ui/src/approve.ts",
    "ui/src/welcome.ts",
    "site/index.html",
    "notes.md",
];

fn no_text(file: &str) -> Option<Vec<u8>> {
    panic!("the reader asked for the text of {file}")
}

fn taken(description: &str) -> App {
    read(description.as_bytes(), FILES, &no_text).unwrap_or_else(|fault| panic!("{fault}"))
}

fn refused(description: &str) -> String {
    match read(description.as_bytes(), FILES, &no_text) {
        Ok(app) => panic!("read without a fault:\n{}", app_reader::plan(&app)),
        Err(fault) => fault.to_string(),
    }
}

/// Pages with an entry and a folder, and these lines under
/// `[pages.scripts]`: the table is line 4, its first line 5.
fn with(lines: &str) -> String {
    format!("[pages]\nsource = \"site\"\nentry = \"ui/src/main.ts\"\n[pages.scripts]\n{lines}")
}

/// A line is a script: its name in the site and the file it is bundled
/// from, in the order written. The plan says each, and that a build
/// refuses where the pages hold a file of a script's name already.
#[test]
fn a_script_of_the_site_besides_the_entrys() {
    let app = taken(&with(
        "\"welcome.mjs\" = \"./ui/src/welcome.ts\"\n\"approve.js\" = \"ui/src/approve.ts\"\n",
    ));
    let scripts: Vec<(&str, &str)> = app
        .pages
        .as_ref()
        .unwrap()
        .scripts
        .iter()
        .map(|script| (script.name.as_str(), script.file.as_str()))
        .collect();
    assert_eq!(
        scripts,
        [
            ("welcome.mjs", "ui/src/welcome.ts"),
            ("approve.js", "ui/src/approve.ts")
        ]
    );
    let plan = app_reader::plan(&app);
    assert!(
        plan.contains(
            "          the bundle's shell: site/index.html\n          script site/welcome.mjs, bundled from ui/src/welcome.ts by the toolkit\n          script site/approve.js, bundled from ui/src/approve.ts by the toolkit\n"
        ),
        "{plan}"
    );
    assert!(
        plan.contains(
            "a build   stops before the folder is made where:\n          a compiled file (.wasm) is among the source of the pages (site/): build it as [module.NAME], or name it by its handle\n          the pages hold a file of the name a script becomes (site/welcome.mjs, site/approve.js)\n"
        ),
        "{plan}"
    );
    // psibase.json names no script
    assert!(!app_reader::manifest(&app).contains("welcome"));

    // pages with no such table have no script, and no entry is needed
    // for one
    assert!(taken("[pages]\n").pages.unwrap().scripts.is_empty());
    assert!(taken(&with("")).pages.unwrap().scripts.is_empty());
    let folder_alone = taken("[pages]\n[pages.scripts]\n\"approve.js\" = \"ui/src/approve.ts\"\n");
    assert_eq!(folder_alone.pages.unwrap().scripts.len(), 1);
}

/// A script's name is a file name of the site that ends in `.js` or
/// `.mjs`, with no folder.
#[test]
fn a_scripts_name_is_a_file_name_of_the_site() {
    for name in [
        "approve",
        "approve.ts",
        "approve.JS",
        "js/approve.js",
        "../approve.js",
        ".js",
        ".mjs",
        ".hidden.js",
        "approve.js ",
        "",
    ] {
        assert_eq!(
            refused(&with(&format!("\"{name}\" = \"ui/src/approve.ts\"\n"))),
            format!("app.toml line 5: [pages.scripts] `{name}` is not a script's name: a file name of the site that ends in .js or .mjs, with no folder (\"approve.js\")")
        );
    }
    assert_eq!(
        refused(&with("'a\\b.js' = \"ui/src/approve.ts\"\n")),
        "app.toml line 5: [pages.scripts] `a\\b.js` is not a script's name: a file name of the site that ends in .js or .mjs, with no folder (\"approve.js\")"
    );
}

/// The entry's own script has a name the build gives it, which no other
/// script takes.
#[test]
fn the_name_of_the_entrys_own_script_is_taken() {
    assert_eq!(ENTRY_SCRIPT, "app.js");
    assert_eq!(
        refused(&with(
            "\"approve.js\" = \"ui/src/approve.ts\"\n\"app.js\" = \"ui/src/welcome.ts\"\n"
        )),
        "app.toml line 6: [pages.scripts] app.js is the name the build gives the entry's own script. Choose another"
    );
    // (another ending is another name)
    taken(&with("\"app.mjs\" = \"ui/src/welcome.ts\"\n"));
}

/// A script is bundled from a file of the app.
#[test]
fn a_script_is_bundled_from_a_file_of_the_app() {
    for place in ["ui/src/aprove.ts", "ui/src", "site"] {
        assert_eq!(
            refused(&with(&format!("\"approve.js\" = \"{place}\"\n"))),
            format!("app.toml line 5: [pages.scripts] approve.js names `{place}`, which is not a file of the app")
        );
    }
    assert_eq!(
        refused(&with("\"approve.js\" = \"../other/approve.ts\"\n")),
        "app.toml line 5: [pages.scripts] approve.js is a place inside the app's own folder, written from that folder; `../other/approve.ts` is not"
    );
    assert_eq!(
        refused(&with("\"approve.js\" = \"\"\n")),
        "app.toml line 5: [pages.scripts] approve.js is a place inside the app's own folder, written from that folder; `` is not"
    );
    for written in ["5", "[\"ui/src/approve.ts\"]"] {
        assert_eq!(
            refused(&with(&format!("\"approve.js\" = {written}\n"))),
            "app.toml line 5: [pages.scripts] approve.js is a place in quotes: \"src\""
        );
    }
}

/// `scripts` is a table, and the pages' keys are told with it.
#[test]
fn scripts_is_a_table_of_the_pages() {
    assert_eq!(
        refused("[pages]\nscripts = [\"ui/src/approve.ts\"]\n"),
        "app.toml line 2: [pages.scripts] is a table: under it a line for each script, the name it has in the site and the file it is bundled from (\"approve.js\" = \"ui/src/approve.ts\")"
    );
    assert_eq!(
        refused("[pages]\nscript = \"ui/src/approve.ts\"\n"),
        "app.toml line 2: [pages] has no key `script`. Its keys are: entry, source, single-page, and the tables [pages.policy] and [pages.scripts]"
    );
}
