//! The folder to deploy, made from parts that are already built.
//!
//! Nothing is compiled by these tests: the "modules" are a few bytes that
//! begin as a module does. Each project is written into a folder of its
//! own under the build's scratch folder and removed when its test ends.

use app_build::{layout, read, schema_layout};
use ipfs_core::compress::{compress, BEST, INTERACTIVE};
use std::fs;
use std::path::{Path, PathBuf};

/// A project, the folder of what is built for it, and where its folder
/// to deploy goes: `project/`, `built/` and `out/` of one scratch folder.
struct Made(PathBuf);

impl Made {
    /// `files`: path under the scratch folder, and what is in the file.
    fn new(name: &str, files: &[(&str, &str)]) -> Made {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("app-layout-{name}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        for (path, text) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Made(dir)
    }

    fn layout(&self) -> Result<Vec<String>, String> {
        let project = self.0.join("project");
        let app = read(&project).unwrap_or_else(|fault| panic!("{fault}"));
        layout(&project, &app, &self.0.join("built"), &self.0.join("out"))
    }

    fn out(&self, file: &str) -> Vec<u8> {
        fs::read(self.0.join("out").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    /// What the layout says of a folder it does not make, with the
    /// scratch folder's own path taken out.
    fn refused(&self) -> String {
        let why = self.layout().unwrap_err();
        why.replace(&format!("{}/", self.0.display()), "")
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const MODULE: &str = "\0asm\x01\0\0\0 the service";
const ASKS: &str = "\0asm\x01\0\0\0 the query service";
/// (Long enough, and varied enough, that Brotli's best quality and the one
/// below it give other bytes: the test says so before it relies on it.)
const PLUGIN: &str = "\0asm\x01\0\0\0 the plugin: a page asks it to sign in, to list what the \
     account holds, to move a token from one account to another, to name the account that pays, \
     to ask the wallet for a key, to show what a transaction will do before it is sent, to send \
     it, to say what came of it, to list the transactions that were sent and what came of each, \
     to move a token back, to list what the other account holds, and to sign out. A page asks \
     the plugin and the plugin asks the wallet; the wallet asks the person, and nothing is sent \
     that the person did not see first. The plugin, the page and the wallet are three programs.";
const VIEW: &str = "\0asm\x01\0\0\0 the terminal view";
const CRATE: &str = "[package]\nname = \"x\"\n";

/// An app with every kind of part that is laid out today.
fn whole(name: &str, more: &[(&'static str, &'static str)]) -> Made {
    let mut files: Vec<(&str, &str)> = vec![
        (
            "project/app.toml",
            "account = \"x\"\n[service]\n[query]\n[plugin]\n[cli]\n[nodelocal]\n\
              [pages]\nsource = \"pages\"\n\
              [dependencies]\ntokens = \"moves tokens\"\n",
        ),
        ("project/service/Cargo.toml", CRATE),
        ("project/query/Cargo.toml", CRATE),
        ("project/client-plugin/Cargo.toml", CRATE),
        ("project/cli/Cargo.toml", CRATE),
        ("project/nodelocal/Cargo.toml", CRATE),
        ("project/notes/index.html", "not a page"),
        ("project/pages/index.html", "<p>the page</p>"),
        ("project/pages/img/a.svg", "<svg/>"),
        ("project/profile.json", "{\"name\":\"X\"}\n"),
        ("project/terms-of-service.md", "Be kind.\n"),
        ("project/appstore/listing.md", "# X\n"),
        ("project/appstore/img/icon.svg", "<svg/>"),
        ("built/service.wasm", MODULE),
        (
            "built/service.schema.json",
            "{\"service\":\"x\",\"actions\":{}}",
        ),
        ("built/query.wasm", ASKS),
        ("built/query.schema.json", "{\"service\":\"x\"}"),
        ("built/plugin.wasm", PLUGIN),
        ("built/cli.wasm", VIEW),
        ("built/nodelocal.wasm", MODULE),
    ];
    files.extend_from_slice(more);
    Made::new(name, &files)
}

/// The file a compressed file of the folder is of.
fn unpacked(stream: &[u8]) -> Vec<u8> {
    ipfs_core::compress::decompress_up_to(stream, 1 << 20).unwrap()
}

/// Every file of the folder, and where each part went: services as they
/// were compiled with their schema beside them, the plugin and the
/// terminal view compressed, the pages from the folder that is taken as
/// it is with the policy beside them, the project's own files as they
/// are, and the manifest.
#[test]
fn every_part_goes_where_it_runs() {
    let made = whole("whole", &[]);
    assert_eq!(
        made.layout().unwrap(),
        [
            "appstore/img/icon.svg",
            "appstore/listing.md",
            "cli/cli.wasm.br",
            "client/client-plugin.wasm.br",
            "profile.json",
            "psibase.json",
            "server/nodelocal.wasm",
            "server/x-query.schema.json",
            "server/x-query.wasm",
            "server/x.schema.json",
            "server/x.wasm",
            "site/_csp",
            "site/img/a.svg",
            "site/index.html",
            "terms-of-service.md",
        ]
    );
    assert_eq!(made.out("server/x.wasm"), MODULE.as_bytes());
    assert_eq!(made.out("server/x-query.wasm"), ASKS.as_bytes());
    assert_eq!(made.out("server/nodelocal.wasm"), MODULE.as_bytes());
    assert_eq!(
        made.out("server/x.schema.json"),
        b"{\n  \"service\": \"x\",\n  \"actions\": {}\n}\n"
    );
    assert_eq!(
        unpacked(&made.out("client/client-plugin.wasm.br")),
        PLUGIN.as_bytes()
    );
    // The compressed form is the file store's own, at its best quality.
    let best = compress(PLUGIN.as_bytes(), BEST);
    assert_ne!(best, compress(PLUGIN.as_bytes(), INTERACTIVE));
    assert_eq!(made.out("client/client-plugin.wasm.br"), best);
    assert_eq!(unpacked(&made.out("cli/cli.wasm.br")), VIEW.as_bytes());
    assert_eq!(made.out("site/index.html"), b"<p>the page</p>");
    assert_eq!(made.out("site/img/a.svg"), b"<svg/>");
    assert_eq!(made.out("profile.json"), b"{\"name\":\"X\"}\n");
    assert_eq!(made.out("appstore/img/icon.svg"), b"<svg/>");

    // The policy file is the policy of the manifest, and the manifest is
    // the one the description gives.
    let project = made.0.join("project");
    let app = read(&project).unwrap();
    assert_eq!(
        made.out("site/_csp"),
        app.pages.as_ref().unwrap().policy.as_bytes()
    );
    assert_eq!(
        made.out("psibase.json"),
        app_build::manifest(&app).as_bytes()
    );
    // The pages' folder is the site itself: it is not a folder of the site.
    assert!(!made.0.join("out/site/pages").exists());
    assert!(!made.0.join("out/notes").exists());
}

#[test]
fn single_page_mode_is_a_file_beside_the_pages() {
    let made = Made::new(
        "spa",
        &[
            ("project/app.toml", "[pages]\nsingle-page = true\n"),
            ("project/site/index.html", "<p>one page</p>"),
        ],
    );
    assert_eq!(
        made.layout().unwrap(),
        ["psibase.json", "site/_csp", "site/_spa", "site/index.html"]
    );
    assert_eq!(made.out("site/_spa"), b"");
}

#[test]
fn a_folder_that_is_there_already_is_not_written_into() {
    let made = whole("there", &[("out/keep.txt", "mine")]);
    assert_eq!(
        made.refused(),
        "out is there already: the folder to deploy is made new. Name another, or remove that \
         one first"
    );
    assert_eq!(fs::read_dir(made.0.join("out")).unwrap().count(), 1);
}

/// A part that is not built, a file that is no module, a schema that is
/// not there or is not JSON: each is said, and no folder is begun.
#[test]
fn a_part_that_cannot_be_taken() {
    let said = |name: &str, path: &str, text: Option<&str>| {
        let made = whole(name, &[]);
        match text {
            Some(text) => fs::write(made.0.join(path), text).unwrap(),
            None => fs::remove_file(made.0.join(path)).unwrap(),
        }
        let why = made.refused();
        assert!(!made.0.join("out").exists(), "a folder was begun");
        why
    };
    let why = said("no-module", "built/cli.wasm", None);
    assert!(
        why.starts_with("the built [cli] is not there to take: built/cli.wasm ("),
        "{why}"
    );
    assert_eq!(
        said("no-wasm", "built/plugin.wasm", Some("<html>")),
        "built/plugin.wasm is not a WebAssembly module (it does not begin with \\0asm)"
    );
    let why = said("no-schema", "built/query.schema.json", None);
    assert!(
        why.starts_with("the schema of [query] is not there to take: built/query.schema.json ("),
        "{why}"
    );
    assert_eq!(
        said(
            "bad-schema",
            "built/service.schema.json",
            Some("{\"a\": [1, 2}")
        ),
        "built/service.schema.json is not JSON: a `}` closes nothing, at byte 12"
    );
}

/// PAGES THAT ARE BUNDLED FROM AN ENTRY ARE THE TOOLKIT'S TO BUILD. This
/// command lays out pages that are taken as they are, and runs no
/// bundler and no command of the pages' own: an app whose pages have an
/// entry is refused in words, and no folder is begun.
#[test]
fn pages_bundled_from_an_entry_are_the_toolkits_to_build() {
    let made = Made::new(
        "bundled",
        &[
            ("project/app.toml", "[pages]\nentry = \"ui/src/main.ts\"\n"),
            ("project/ui/src/main.ts", "export {}\n"),
            ("project/ui/index.html", "<p>a page</p>"),
            ("project/site/index.html", "<p>another</p>"),
        ],
    );
    assert_eq!(
        made.refused(),
        "the pages are bundled from ui/src/main.ts ([pages] entry), and the toolkit is what \
         bundles pages: this command runs no bundler, and lays out only pages that are a folder \
         taken as it is ([pages] source). Nothing was written"
    );
    assert!(!made.0.join("out").exists());

    // with a folder of pages beside the entry, the same: the bundle is
    // not this command's to make, and the folder is not laid out without
    let made = Made::new(
        "bundled-beside",
        &[
            (
                "project/app.toml",
                "[pages]\nsource = \"site\"\nentry = \"ui/src/main.ts\"\n",
            ),
            ("project/ui/src/main.ts", "export {}\n"),
            ("project/site/index.html", "<p>the shell</p>"),
        ],
    );
    assert!(
        made.refused().starts_with(
            "the pages are bundled from ui/src/main.ts ([pages] entry), and the toolkit is what \
             bundles pages: "
        ),
        "{}",
        made.refused()
    );
    assert!(!made.0.join("out").exists());
}

/// A SCRIPT OF THE SITE IS THE TOOLKIT'S TO BUNDLE TOO: pages that are a
/// folder taken as it is, with a script beside them, are not laid out
/// by this command, which runs no bundler.
#[test]
fn a_script_of_the_site_is_the_toolkits_to_bundle() {
    let made = Made::new(
        "script",
        &[
            (
                "project/app.toml",
                "[pages]\n[pages.scripts]\n\"approve.js\" = \"ui/approve.ts\"\n",
            ),
            ("project/ui/approve.ts", "export {}\n"),
            ("project/site/index.html", "<p>a page</p>"),
        ],
    );
    assert_eq!(
        made.refused(),
        "the site has the script approve.js, bundled from ui/approve.ts ([pages.scripts]), and \
         the toolkit is what bundles: this command runs no bundler. Nothing was written"
    );
    assert!(!made.0.join("out").exists());
}

/// A WASM FOR THE PAGE IS NOT THIS COMMAND'S TO MAKE YET: an app that
/// has a module is refused by the table's name, and the folder is not
/// made without it.
#[test]
fn a_module_for_the_page_is_not_made_here() {
    let made = Made::new(
        "module",
        &[
            ("project/app.toml", "[pages]\n[module.gate]\n"),
            ("project/modules/gate/gate.cpp", "// gate\n"),
            ("project/site/index.html", "<p>a page</p>"),
        ],
    );
    assert_eq!(
        made.refused(),
        "[module.gate] is a wasm for the page, and this command makes none yet: the toolkit \
         builds a module, and carries one that is named by its handle. Nothing was written"
    );
    assert!(!made.0.join("out").exists());
}

/// The site's settings come from the description: a settings file
/// among the pages is refused, not written over.
#[test]
fn a_settings_file_among_the_pages() {
    let made = whole("csp", &[("project/pages/_csp", "default-src *;")]);
    assert_eq!(
        made.refused(),
        "the pages hold a file `_csp`: the site's settings are written from app.toml ([pages] \
         single-page, [pages.policy]). Take the file out of pages/"
    );
    // a file of that name further down is a page like any other
    let made = whole("csp-below", &[("project/pages/docs/_csp", "a page")]);
    made.layout().unwrap();
    assert_eq!(made.out("site/docs/_csp"), b"a page");
}

/// The schema's layout: two spaces a level, one member or element a
/// line, in the order written, nothing in a text touched.
#[test]
fn a_schema_is_written_in_one_layout() {
    let compact = br#"{"service":"x","n":[1,-2.5e3,true,null],"empty":{},"none":[ ],"t":{"a b":"{[,:]} \" \\","u":"\u00e9"}}"#;
    let laid = br#"{
  "service": "x",
  "n": [
    1,
    -2.5e3,
    true,
    null
  ],
  "empty": {},
  "none": [],
  "t": {
    "a b": "{[,:]} \" \\",
    "u": "\u00e9"
  }
}
"#;
    assert_eq!(
        String::from_utf8(schema_layout(compact).unwrap()).unwrap(),
        String::from_utf8(laid.to_vec()).unwrap()
    );
    // the same from any spacing, and from its own output
    let spaced = String::from_utf8(compact.to_vec())
        .unwrap()
        .replace(",\"", " ,\r\n\t\"");
    assert_eq!(schema_layout(spaced.as_bytes()).unwrap(), laid);
    assert_eq!(schema_layout(laid).unwrap(), laid);
    assert_eq!(schema_layout(b"{}").unwrap(), b"{}\n");

    assert_eq!(
        schema_layout(b"{\"a\": [1}").unwrap_err(),
        "a `}` closes nothing, at byte 9"
    );
    assert_eq!(
        schema_layout(b"{\"a\": {").unwrap_err(),
        "2 `{` or `[` are not closed"
    );
    assert_eq!(schema_layout(b"{\"a").unwrap_err(), "a text is not closed");
    assert_eq!(schema_layout(b" \n").unwrap_err(), "it is empty");
}
