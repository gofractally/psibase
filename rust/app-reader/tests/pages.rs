//! `[pages]`: the pages are bundled from one file (`entry`), which is
//! the toolkit's work, are a folder of files taken as they are
//! (`source`), or both: the folder's files, and the bundle beside them.
//! No build runs a command of the pages' own: the keys `build` and
//! `output`, which named one and where it left the pages, are refused.

use app_reader::{read, App, Pages};

/// The files of a project with pages to bundle and pages to copy.
const FILES: [&str; 6] = [
    "ui/index.html",
    "ui/src/main.ts",
    "ui/src/page.css",
    "site/index.html",
    "site/img/a.svg",
    "notes.md",
];

fn no_text(file: &str) -> Option<Vec<u8>> {
    panic!("the reader asked for the text of {file}")
}

fn taken(description: &str) -> App {
    read(description.as_bytes(), FILES, &no_text).unwrap_or_else(|fault| panic!("{fault}"))
}

fn pages(description: &str) -> Pages {
    taken(description).pages.expect("the app has pages")
}

fn refused(description: &str) -> String {
    match read(description.as_bytes(), FILES, &no_text) {
        Ok(app) => panic!("read without a fault:\n{}", app_reader::plan(&app)),
        Err(fault) => fault.to_string(),
    }
}

/// What replaces the two keys that left, as a fault says it.
const INSTEAD: &str = "Write the file the pages are bundled from (entry = \"ui/src/main.ts\"), which the toolkit bundles, or name a folder of pages that are taken as they are (source = \"...\")";

/// `entry` is the file the pages are bundled from, by its path from the
/// project's folder. Nothing is copied beside the bundle: no folder is
/// the pages' source, the usual `site/` neither.
#[test]
fn pages_are_bundled_from_an_entry_file() {
    let app = taken("[pages]\nentry = \"ui/src/main.ts\"\nsingle-page = true\n");
    let pages = app.pages.as_ref().unwrap();
    assert_eq!(pages.entry.as_deref(), Some("ui/src/main.ts"));
    assert_eq!(pages.source, None);
    assert!(pages.single_page);
    let plan = app_reader::plan(&app);
    assert!(
        plan.contains(
            "pages     bundled from ui/src/main.ts by the toolkit; the bundle becomes site/\n"
        ),
        "{plan}"
    );
    // (a place is written as any place is)
    assert_eq!(
        pages_of("entry = \"./ui/src/main.ts\"").entry.as_deref(),
        Some("ui/src/main.ts")
    );
}

fn pages_of(line: &str) -> Pages {
    pages(&format!("[pages]\n{line}\n"))
}

/// `source` is a folder whose files are the pages as they are; where
/// neither key is written it is the usual `site/`.
#[test]
fn pages_are_a_folder_taken_as_it_is() {
    let named = pages_of("source = \"ui\"");
    assert_eq!((named.source.as_deref(), named.entry), (Some("ui"), None));
    let usual = pages("[pages]\n");
    assert_eq!((usual.source.as_deref(), usual.entry), (Some("site"), None));
    let plan = app_reader::plan(&taken("[pages]\nsource = \"ui\"\n"));
    assert!(
        plan.contains("pages     ui/, as it is, becomes site/\n"),
        "{plan}"
    );
}

/// THE TWO GO TOGETHER: the folder's files are carried as they are, and
/// the bundle is put beside them. The page the bundle is put into, its
/// shell, is `index.html` of the folder; with no `source` it is the
/// `index.html` of the app's own folder, and no folder is carried.
#[test]
fn an_entry_beside_a_source() {
    let app = taken("[pages]\nentry = \"ui/src/main.ts\"\nsource = \"site\"\n");
    let both = app.pages.as_ref().unwrap();
    assert_eq!(
        (both.entry.as_deref(), both.source.as_deref()),
        (Some("ui/src/main.ts"), Some("site"))
    );
    assert_eq!(both.shell().as_deref(), Some("site/index.html"));
    let plan = app_reader::plan(&app);
    assert!(
        plan.contains(
            "pages     site/, as it is, becomes site/\n          bundled from ui/src/main.ts by the toolkit; the bundle becomes site/\n          the bundle's shell: site/index.html\n"
        ),
        "{plan}"
    );
    // (written the other way round it is the same)
    let other =
        pages("[pages]\nsource = \"site\"\nsingle-page = true\nentry = \"ui/src/main.ts\"\n");
    assert_eq!(
        (other.entry, other.source, other.single_page),
        (both.entry.clone(), both.source.clone(), true)
    );

    // with no source: the app's own index.html, and nothing carried
    let alone = taken("[pages]\nentry = \"ui/src/main.ts\"\n");
    assert_eq!(
        alone.pages.as_ref().unwrap().shell().as_deref(),
        Some("index.html")
    );
    let plan = app_reader::plan(&alone);
    assert!(
        plan.contains(
            "pages     bundled from ui/src/main.ts by the toolkit; the bundle becomes site/\n          the bundle's shell: index.html\n"
        ),
        "{plan}"
    );
    // pages that are a folder alone have no bundle, and no shell of one
    assert_eq!(pages_of("source = \"ui\"").shell(), None);
}

/// THE PAGES' OWN COMMAND LEFT THE FORM. `build` and `output` are each
/// refused by name, with the line, and the fault says what is written
/// instead.
#[test]
fn the_pages_own_command_and_its_output_are_refused() {
    assert_eq!(
        refused("[pages]\nsource = \"ui\"\nbuild = \"yarn build\"\noutput = \"dist\"\n"),
        format!("app.toml line 3: [pages] has the key `build`, which is no longer one: no build runs a command of the pages' own. {INSTEAD}")
    );
    assert_eq!(
        refused("[pages]\noutput = \"dist\"\n"),
        format!("app.toml line 2: [pages] has the key `output`, which is no longer one: there is no command of the pages' own whose output it would be. {INSTEAD}")
    );
    // (with an entry beside it too, and whatever its value is)
    assert_eq!(
        refused("# the pages\r\n[pages]\r\nentry = \"ui/src/main.ts\"\r\nbuild = 5\r\n"),
        format!("app.toml line 4: [pages] has the key `build`, which is no longer one: no build runs a command of the pages' own. {INSTEAD}")
    );
}

/// An entry is a file of the project: one that is not there, a folder,
/// and a place outside the project are each refused.
#[test]
fn an_entry_that_is_no_file_of_the_project_is_refused() {
    for place in ["ui/src/missing.ts", "ui/src", "ui"] {
        assert_eq!(
            refused(&format!("[pages]\nentry = \"{place}\"\n")),
            format!("app.toml line 2: [pages] entry names `{place}`, which is not a file of the app: it is the file the pages are bundled from, by its path from the app's folder (entry = \"ui/src/main.ts\")")
        );
    }
    assert_eq!(
        refused("[pages]\nentry = \"../other/main.ts\"\n"),
        "app.toml line 2: [pages] entry is a place inside the app's own folder, written from that folder; `../other/main.ts` is not"
    );
    assert_eq!(
        refused("[pages]\nentry = 5\n"),
        "app.toml line 2: [pages] entry is a place in quotes: \"src\""
    );
}

/// A key that is not known is refused, and told the keys there are.
#[test]
fn a_key_of_the_pages_that_is_not_known() {
    assert_eq!(
        refused("[pages]\nbundler = \"vite\"\n"),
        "app.toml line 2: [pages] has no key `bundler`. Its keys are: entry, source, single-page, and the tables [pages.policy] and [pages.scripts]"
    );
    assert_eq!(
        refused("[pages]\nentry = \"ui/src/main.ts\"\n[pages.other]\n"),
        "app.toml line 3: [pages] has no key `other`. Its keys are: entry, source, single-page, and the tables [pages.policy] and [pages.scripts]"
    );
}

/// A line of `[pages.policy]` is one part of the policy: its name is a
/// part's name, and its text holds nothing that ends a part or a line.
#[test]
fn a_policy_line_is_one_part_of_the_policy() {
    for name in [
        "\"img src\"",
        "\"img-src;\"",
        "\"\"",
        "\"img_src\"",
        "\"caf\u{e9}\"",
    ] {
        let written = name.trim_matches('"');
        assert_eq!(
            refused(&format!("[pages]\n[pages.policy]\n{name} = \"'self'\"\n")),
            format!("app.toml line 3: [pages.policy] `{written}` is not the name of a part of a policy: letters, digits and hyphens (connect-src)")
        );
    }
    for text in ["'self';img-src *", "'self'\\nimg-src *", "'self'\\r"] {
        assert_eq!(
            refused(&format!("[pages]\n[pages.policy]\nscript-src = \"{text}\"\n")),
            "app.toml line 3: [pages.policy] script-src holds a `;` or a line break: one line here is one part of the policy"
        );
    }
    assert_eq!(
        refused("[pages]\n[pages.policy]\nscript-src = \"'self'\\u0000\"\n"),
        "app.toml line 3: [pages.policy] script-src holds a zero byte: a part of the policy is text"
    );
    // (a part the usual policy has not, with digits and capitals in its
    // name, is added after the others)
    let policy = pages("[pages]\n[pages.policy]\nWorker-Src2 = \"'self'\"\n").policy;
    assert!(
        policy.ends_with("object-src 'none';Worker-Src2 'self';"),
        "{policy}"
    );
}
