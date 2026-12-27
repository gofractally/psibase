//! The folder to deploy, made from parts that are already built.
//!
//! Nothing is compiled by these tests: the "modules" are a few bytes that
//! begin as a module does. Each project is written into a folder of its
//! own under the build's scratch folder and removed when its test ends.

use app_build::{compressed, layout, read, schema_layout};
use std::fs;
use std::io::Read;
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
const PLUGIN: &str = "\0asm\x01\0\0\0 the plugin, the plugin, the plugin, the plugin";
const VIEW: &str = "\0asm\x01\0\0\0 the terminal view";
const CRATE: &str = "[package]\nname = \"x\"\n";

/// An app with every kind of part that is laid out today.
fn whole(name: &str, more: &[(&'static str, &'static str)]) -> Made {
    let mut files: Vec<(&str, &str)> = vec![
        (
            "project/app.toml",
            "account = \"x\"\n[service]\n[query]\n[plugin]\n[cli]\n[nodelocal]\n\
              [pages]\nbuild = \"make pages\"\noutput = \"dist\"\n\
              [dependencies]\ntokens = \"moves tokens\"\n",
        ),
        ("project/service/Cargo.toml", CRATE),
        ("project/query/Cargo.toml", CRATE),
        ("project/client-plugin/Cargo.toml", CRATE),
        ("project/cli/Cargo.toml", CRATE),
        ("project/nodelocal/Cargo.toml", CRATE),
        ("project/site/index.src.html", "not a page yet"),
        ("project/site/dist/index.html", "<p>the page</p>"),
        ("project/site/dist/img/a.svg", "<svg/>"),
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

fn unpacked(stream: &[u8]) -> Vec<u8> {
    let mut module = Vec::new();
    brotli::Decompressor::new(stream, 4096)
        .read_to_end(&mut module)
        .unwrap();
    module
}

/// Every file of the folder, and where each part went: services as they
/// were compiled with their schema beside them, the plugin and the
/// terminal view compressed, the pages from their build's output with
/// the policy beside them, the project's own files as they are, and the
/// manifest.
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
            "server/query.schema.json",
            "server/query.wasm",
            "server/service.schema.json",
            "server/service.wasm",
            "site/_csp",
            "site/img/a.svg",
            "site/index.html",
            "terms-of-service.md",
        ]
    );
    assert_eq!(made.out("server/service.wasm"), MODULE.as_bytes());
    assert_eq!(made.out("server/query.wasm"), ASKS.as_bytes());
    assert_eq!(made.out("server/nodelocal.wasm"), MODULE.as_bytes());
    assert_eq!(
        made.out("server/service.schema.json"),
        b"{\n  \"service\": \"x\",\n  \"actions\": {}\n}\n"
    );
    assert_eq!(
        unpacked(&made.out("client/client-plugin.wasm.br")),
        PLUGIN.as_bytes()
    );
    assert_ne!(made.out("client/client-plugin.wasm.br"), PLUGIN.as_bytes());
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
    // What the pages are built FROM is not in the folder.
    assert!(!made.0.join("out/site/index.src.html").exists());
    assert!(!made.0.join("out/site/dist").exists());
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

#[test]
fn pages_that_are_not_built() {
    let made = whole("no-pages", &[]);
    fs::remove_dir_all(made.0.join("project/site/dist")).unwrap();
    assert_eq!(
        made.refused(),
        "the pages are not built: project/site/dist is not there. Run `make pages` in site/ first"
    );
    assert!(!made.0.join("out").exists());
}

/// The site's settings come from the description: a settings file that
/// the pages' own build left is refused, not written over.
#[test]
fn a_settings_file_among_the_pages() {
    let made = whole("csp", &[("project/site/dist/_csp", "default-src *;")]);
    assert_eq!(
        made.refused(),
        "the pages hold a file `_csp`: the site's settings are written from app.toml ([pages] \
         single-page, [pages.policy]). Take the file out of site/dist/"
    );
    // a file of that name further down is a page like any other
    let made = whole("csp-below", &[("project/site/dist/docs/_csp", "a page")]);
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

/// The compressed form is one Brotli stream of the whole module, the
/// same bytes each time.
#[test]
fn a_module_is_compressed_whole_and_the_same_each_time() {
    let module: Vec<u8> = (0..20_000u32)
        .flat_map(|n| (n % 251).to_le_bytes())
        .collect();
    let stream = compressed(&module);
    assert!(stream.len() < module.len() / 4);
    assert_eq!(unpacked(&stream), module);
    assert_eq!(compressed(&module), stream);
    assert_eq!(unpacked(&compressed(b"")), b"");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A module has ONE compressed form in the tree: the file store's
/// (`files_format::compress` at its best quality). The settings are held
/// to that source, and the bytes to two files compressed by the tree's
/// own command (`cargo-psibase compress-site`, which uses that rule).
#[test]
fn the_compressed_form_is_the_file_stores() {
    let store = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/user/Ipfs/core/src/lib.rs"),
    )
    .unwrap();
    for word in [
        format!("pub const BEST: u32 = {};", app_build::QUALITY),
        format!("pub const WINDOW: u32 = {};", app_build::WINDOW),
        "brotli::CompressorWriter::new(".to_string(),
    ] {
        assert!(store.contains(&word), "the file store has no `{word}`");
    }
    assert_eq!(
        hex(&compressed("the plugin, ".repeat(100).as_bytes())),
        "1baf04f825cbd0e88a13c36a019d9c32d10b"
    );
    let mixed: Vec<u8> = (0..3000u32)
        .map(|n| ((n * n + 7 * n) % 251) as u8)
        .collect();
    assert_eq!(
        hex(&compressed(&mixed)),
        "\
         1bb70bf867609cce4807986444c8489caf783454c9dd09000010246e491533afc8c2eef557a48479\
         58dd0643d82e73962e13d8f6221ad4cfd4ccb9108fde158a3991cfffb01ce14c7e735c53e8e429c1\
         a5439320a9e802f666b9398bc70842bbf65d3cdf520071c287bc102c72556c8a5a4d33c01e547acb\
         feefd4871809fc9d8f9547b9e94ab3c1a84fa75b8b53a3438343a3538b5ba74f54189bb4ae5b54f9\
         d8f99f805148fdcebfac77e501d6206d15655a7c2512bc40f69920062cf1c5df69b713221e2de6e4\
         9ad90bd0a99024683aae84a75361cdf12d9973c4f2235ffe244668375afc224793d91f24fad21628\
         439fcdb413666cd485994b205fd7bb0b23bdcc5424b94908008b46a1d05804\
         "
    );
}
