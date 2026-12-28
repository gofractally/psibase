//! The reader as a module: what it is asked and what it answers, in
//! bytes. The toolkit runs the reader as a WebAssembly module, and its
//! adapter reads this layout; the functions here are what the module's
//! exports `plan` and `cargo` answer with, so the layout is held on any
//! machine, with no module built.

use app_reader::{read, wire, App, Language, Made, Origin};

// ---- what the module is asked: a length before each text --------------------

fn field(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(bytes);
    out
}

fn asked(description: &str, names: &[&str]) -> Vec<u8> {
    let mut out = field(description.as_bytes());
    for name in names {
        out.extend(field(name.as_bytes()));
    }
    out
}

// ---- what it answers, read as the toolkit's adapter reads it ----------------

struct Reply<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reply<'a> {
    fn of(bytes: &'a [u8]) -> Reply<'a> {
        Reply { bytes, at: 0 }
    }
    fn tag(&mut self) -> bool {
        let byte = self.bytes[self.at];
        self.at += 1;
        assert!(byte < 2, "a tag is 0 or 1, and this one is {byte}");
        byte == 1
    }
    fn byte(&mut self) -> u8 {
        self.at += 1;
        self.bytes[self.at - 1]
    }
    fn number(&mut self) -> u32 {
        let four: [u8; 4] = self.bytes[self.at..self.at + 4].try_into().unwrap();
        self.at += 4;
        u32::from_le_bytes(four)
    }
    fn float(&mut self) -> f64 {
        let eight: [u8; 8] = self.bytes[self.at..self.at + 8].try_into().unwrap();
        self.at += 8;
        f64::from_le_bytes(eight)
    }
    fn text(&mut self) -> String {
        let size = self.number() as usize;
        let text = std::str::from_utf8(&self.bytes[self.at..self.at + size]).unwrap();
        self.at += size;
        text.to_string()
    }
    fn option(&mut self) -> Option<String> {
        self.tag().then(|| self.text())
    }
    fn list(&mut self) -> Vec<String> {
        (0..self.number()).map(|_| self.text()).collect()
    }
    fn ended(&self) -> bool {
        self.at == self.bytes.len()
    }
}

const FILES: [&str; 12] = [
    "service/Cargo.toml",
    "service/src/lib.rs",
    "query/b.cpp",
    "query/a.cpp",
    "include/app.hpp",
    "libraries/tally/src/t.c",
    "site/index.html",
    "ui/main.ts",
    "ui/approve.ts",
    "modules/miner/Cargo.toml",
    "modules/hash/h.cpp",
    "profile.json",
];

const HANDLE: &str = "bafybeig7fq4fdftliv5tukd6yucn3r4efz357bg5uwasvv5nuehhb4ag2q";
const WASM: &str = "bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu";

/// The crate files, for the reader that is given texts.
fn text_of(file: &str) -> Option<Vec<u8>> {
    match file {
        "service/Cargo.toml" => Some(b"[package]\nname = \"shop\"\n".to_vec()),
        "modules/miner/Cargo.toml" => Some(b"[package]\nname = \"miner\"\n".to_vec()),
        other => panic!("the reader asked for the text of {other}"),
    }
}

fn taken(description: &str) -> App {
    read(description.as_bytes(), FILES, &text_of).unwrap_or_else(|fault| panic!("{fault}"))
}

fn description() -> String {
    format!(
        "account = \"shop\"\nname = \"shop-store\"\n[service]\n[query]\nuses = [\"tally\", \"k1\"]\nstack-size = 65536\n[lib.k1]\nhandle = \"{HANDLE}\"\nlocations = [\"https://example.invalid/k1.tar.gz\"]\ninclude-as = \"k1\"\nsources = [\"src/a.c\"]\ndefines = [\"A=1\"]\n[pages]\nentry = \"ui/main.ts\"\nsource = \"site\"\nsingle-page = true\n[dependencies]\ntokens = \"moves tokens\"\n"
    )
}

/// The parts, the pages, the libraries, what is carried, the
/// dependencies and `psibase.json`, as the reply says them in order.
struct Said {
    account: Option<String>,
    name: Option<String>,
    /// role, source, the C++ sources (None: Rust), uses, stack, own
    /// headers, file
    units: Vec<(
        String,
        String,
        Option<Vec<String>>,
        Vec<String>,
        u32,
        Option<String>,
        String,
    )>,
    /// source, entry, single-page, policy
    pages: Option<(Option<String>, Option<String>, bool, String)>,
    /// name, users, and of an outside one: handle, locations, include,
    /// include-as, sources, defines (of the project's own: its folder)
    libraries: Vec<(String, Vec<String>, Result<Outside, String>)>,
    carried: Vec<String>,
    dependencies: Vec<(String, String, bool)>,
    manifest: String,
}

type Outside = (
    String,
    Vec<String>,
    String,
    Option<String>,
    Option<Vec<String>>,
    Vec<String>,
);

fn said_of(reply: &mut Reply) -> Said {
    assert!(reply.tag(), "the reply is a fault");
    let (account, name) = (reply.option(), reply.option());
    let units = (0..reply.number())
        .map(|_| {
            let (role, source) = (reply.text(), reply.text());
            let cpp = reply.tag().then(|| reply.list());
            (
                role,
                source,
                cpp,
                reply.list(),
                reply.number(),
                reply.option(),
                reply.text(),
            )
        })
        .collect();
    let pages = reply
        .tag()
        .then(|| (reply.option(), reply.option(), reply.tag(), reply.text()));
    let libraries = (0..reply.number())
        .map(|_| {
            let (name, users) = (reply.text(), reply.list());
            let origin = match reply.tag() {
                false => Err(reply.text()),
                true => Ok((
                    reply.text(),
                    reply.list(),
                    reply.text(),
                    reply.option(),
                    reply.tag().then(|| reply.list()),
                    reply.list(),
                )),
            };
            (name, users, origin)
        })
        .collect();
    let carried = reply.list();
    let dependencies = (0..reply.number())
        .map(|_| (reply.text(), reply.text(), reply.tag()))
        .collect();
    Said {
        account,
        name,
        units,
        pages,
        libraries,
        carried,
        dependencies,
        manifest: reply.text(),
    }
}

/// A PLAN IS ANSWERED IN THE LAYOUT THE TOOLKIT'S ADAPTER READS: a tag
/// that is 1, then the account, the project's name, the parts, the
/// pages, the libraries, what is carried, the dependencies, and
/// `psibase.json` as the last text. Where the app has no module and no
/// script NOTHING follows it: the adapter refuses a reply with bytes it
/// has not read.
#[test]
fn a_plan_is_answered_in_the_layout_the_toolkit_reads() {
    let app = taken(&description());
    let bytes = wire::plan(&asked(&description(), &FILES));
    let mut reply = Reply::of(&bytes);
    let said = said_of(&mut reply);
    assert!(reply.ended(), "bytes follow psibase.json");

    assert_eq!(
        (said.account, said.name),
        (app.account.clone(), app.name.clone())
    );
    let strings = |texts: &[&str]| texts.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    assert_eq!(
        said.units,
        [
            (
                "service".to_string(),
                "service".to_string(),
                None,
                Vec::new(),
                0,
                None,
                "server/shop-store.wasm".to_string()
            ),
            (
                "query".to_string(),
                "query".to_string(),
                Some(strings(&["query/a.cpp", "query/b.cpp"])),
                strings(&["tally", "k1"]),
                65536,
                Some("include".to_string()),
                "server/shop-store-query.wasm".to_string()
            ),
        ]
    );
    let pages = app.pages.as_ref().unwrap();
    assert_eq!(
        said.pages,
        Some((
            Some("site".to_string()),
            Some("ui/main.ts".to_string()),
            true,
            pages.policy.clone()
        ))
    );
    assert_eq!(
        said.libraries,
        [
            (
                "tally".to_string(),
                strings(&["query"]),
                Err("libraries/tally".to_string())
            ),
            (
                "k1".to_string(),
                strings(&["query"]),
                Ok((
                    HANDLE.to_string(),
                    strings(&["https://example.invalid/k1.tar.gz"]),
                    "include".to_string(),
                    Some("k1".to_string()),
                    Some(strings(&["src/a.c"])),
                    strings(&["A=1"])
                ))
            ),
        ]
    );
    assert_eq!(said.carried, ["profile.json"]);
    let needs: Vec<(String, String, bool)> = app
        .dependencies
        .iter()
        .map(|d| (d.account.clone(), d.reason.clone(), d.by_build))
        .collect();
    assert_eq!(said.dependencies, needs);
    assert_eq!(
        needs.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(),
        ["http", "ipfs", "setcode", "tokens"]
    );
    assert_eq!(said.manifest, app_reader::manifest(&app));

    // the smallest app, byte for byte
    let pages_alone = taken("[pages]\n");
    let mut expected = vec![1u8, 0, 0];
    expected.extend(0u32.to_le_bytes()); // no part
    expected.extend([1u8, 1]); // pages, with a source
    expected.extend(field(b"site"));
    expected.extend([0u8, 0]); // no entry, not single-page
    expected.extend(field(pages_alone.pages.as_ref().unwrap().policy.as_bytes()));
    expected.extend(0u32.to_le_bytes()); // no library
    expected.extend(1u32.to_le_bytes()); // one file carried
    expected.extend(field(b"profile.json"));
    expected.extend(1u32.to_le_bytes()); // one dependency
    expected.extend(field(b"ipfs"));
    expected.extend(field(
        b"keeps the app's folder, and serves the site from it",
    ));
    expected.push(1);
    expected.extend(field(app_reader::manifest(&pages_alone).as_bytes()));
    assert_eq!(wire::plan(&asked("[pages]\n", &FILES)), expected);
}

/// A FAULT IS A TAG THAT IS 0, ITS LINE, AND ITS WORDS as the fault says
/// itself (`app.toml line 2: ...`). The line is 0 where the fault is of
/// the whole file. What is not a description and names, each with its
/// length before it, is a fault of that kind too.
#[test]
fn a_fault_is_answered_with_its_line() {
    let fault = |asked: &[u8]| {
        let bytes = wire::plan(asked);
        let mut reply = Reply::of(&bytes);
        assert!(!reply.tag(), "the reply is a plan");
        let answer = (reply.number(), reply.text());
        assert!(reply.ended());
        answer
    };
    let written = "[pages]\noutput = \"dist\"\n";
    let read = read(written.as_bytes(), FILES, &text_of).unwrap_err();
    assert_eq!(read.line, Some(2));
    assert_eq!(fault(&asked(written, &FILES)), (2, read.to_string()));
    assert_eq!(
        fault(&asked("", &FILES)),
        (
            0,
            "app.toml: the app has no part: write at least one of [service], [query], [plugin], [cli], [pages]"
                .to_string()
        )
    );
    // a name the reader refuses
    assert_eq!(fault(&asked("[pages]\n", &["site/../x"])).0, 0);

    let malformed = (0, "app.toml: malformed reader input".to_string());
    assert_eq!(fault(&[]), malformed);
    assert_eq!(fault(&[9, 0, 0, 0, b'x']), malformed);
    let mut short_name = asked("[pages]\n", &[]);
    short_name.extend([200, 0, 0, 0, b's']);
    assert_eq!(fault(&short_name), malformed);
    let mut not_text = asked("[pages]\n", &[]);
    not_text.extend(field(&[b's', 0xff]));
    assert_eq!(fault(&not_text), malformed);
}

/// THE MODULE IS GIVEN NAMES AND NO TEXT, so it does not name a Rust
/// part's crate: a Rust part is a tag that is 0 and no more, and the
/// plan is read without any `Cargo.toml` being asked for.
#[test]
fn a_crate_is_not_named_where_no_text_is_given() {
    let bytes = wire::plan(&asked("account = \"shop\"\n[service]\n", &FILES));
    let said = said_of(&mut Reply::of(&bytes));
    assert_eq!(said.units.len(), 1);
    assert_eq!(
        (said.units[0].0.as_str(), &said.units[0].2),
        ("service", &None)
    );
    // (the reader that is given texts names it)
    let app = taken("account = \"shop\"\n[service]\n");
    assert_eq!(
        app.units[0].language,
        Language::Rust {
            package: "shop".to_string()
        }
    );
}

/// A MODULE OR A SCRIPT FOLLOWS `psibase.json`: the layout the adapter
/// reads has no place for either, so where an app has one the reply
/// goes on after the last text: the modules, then the scripts. A
/// library says the modules it is compiled into after the parts, each
/// by its table's name.
#[test]
fn a_module_or_a_script_follows_the_manifest() {
    let written = format!(
        "account = \"shop\"\n[service]\n[pages]\nentry = \"ui/main.ts\"\nsource = \"site\"\n[pages.scripts]\n\"approve.js\" = \"ui/approve.ts\"\n[module.miner]\n[module.hash]\nuses = [\"tally\"]\nstack-size = 4096\n[module.wallet]\nhandle = \"{WASM}\"\nlocations = [\"https://example.invalid/wallet.wasm\"]\n"
    );
    let app = taken(&written);
    assert!(matches!(app.modules[2].made, Made::Carried { .. }));
    let bytes = wire::plan(&asked(&written, &FILES));
    let mut reply = Reply::of(&bytes);
    let said = said_of(&mut reply);
    assert_eq!(said.units.len(), 1);
    assert_eq!(
        said.libraries,
        [(
            "tally".to_string(),
            vec!["module.hash".to_string()],
            Err("libraries/tally".to_string())
        )]
    );
    assert!(matches!(app.libraries[0].origin, Origin::Project { .. }));
    assert!(!reply.ended(), "nothing follows psibase.json");

    // the modules, in the order of their names
    assert_eq!(reply.number(), 3);
    assert_eq!(
        (reply.text(), reply.text(), reply.tag()),
        ("hash".to_string(), "site/hash.wasm".to_string(), true)
    );
    assert_eq!(reply.text(), "modules/hash");
    assert!(reply.tag(), "C++");
    assert_eq!(reply.list(), ["modules/hash/h.cpp"]);
    assert_eq!(reply.list(), ["tally"]);
    assert_eq!(reply.number(), 4096);
    assert_eq!(reply.option(), Some("include".to_string()));

    assert_eq!(
        (reply.text(), reply.text(), reply.tag()),
        ("miner".to_string(), "site/miner.wasm".to_string(), true)
    );
    assert_eq!(reply.text(), "modules/miner");
    assert!(!reply.tag(), "Rust");
    assert!(reply.list().is_empty());
    assert_eq!(reply.number(), 0);
    assert_eq!(reply.option(), None);

    assert_eq!(
        (reply.text(), reply.text(), reply.tag()),
        ("wallet".to_string(), "site/wallet.wasm".to_string(), false)
    );
    assert_eq!(reply.text(), WASM);
    assert_eq!(reply.list(), ["https://example.invalid/wallet.wasm"]);

    // the scripts, in the order written
    assert_eq!(reply.number(), 1);
    assert_eq!(
        (reply.text(), reply.text()),
        ("approve.js".to_string(), "ui/approve.ts".to_string())
    );
    assert!(reply.ended());

    // a script alone: no module, and the one script
    let bytes = wire::plan(&asked(
        "[pages]\n[pages.scripts]\n\"approve.js\" = \"ui/approve.ts\"\n",
        &FILES,
    ));
    let mut reply = Reply::of(&bytes);
    said_of(&mut reply);
    assert_eq!(reply.number(), 0);
    assert_eq!(reply.number(), 1);
    assert_eq!(
        (reply.text(), reply.text()),
        ("approve.js".to_string(), "ui/approve.ts".to_string())
    );
    assert!(reply.ended());
}

/// A value of a `Cargo.toml`, as the reply says it.
#[derive(Debug, PartialEq)]
enum Value {
    Table(Vec<(String, Value)>),
    Array(Vec<Value>),
    Text(String),
    Bool(bool),
    Number(f64),
}

fn value(reply: &mut Reply) -> Value {
    match reply.byte() {
        0 => Value::Table(
            (0..reply.number())
                .map(|_| (reply.text(), value(reply)))
                .collect(),
        ),
        1 => Value::Array((0..reply.number()).map(|_| value(reply)).collect()),
        2 => Value::Text(reply.text()),
        3 => Value::Bool(reply.tag()),
        4 => Value::Number(reply.float()),
        other => panic!("{other} is no kind of value"),
    }
}

/// `cargo` ANSWERS A `Cargo.toml` AS A TREE OF VALUES, for the toolkit
/// to look into: a tag that is 1, then the file's top table. A table is
/// 0, a count, and a key and a value each; a list 1, a count and the
/// values; a text 2; true or false 3 and a tag; a number 4 and eight
/// bytes. It is asked with the file's bytes alone, their length first.
#[test]
fn cargo_answers_a_tree_of_values() {
    let written = "[package]\nname = \"shop\"\nedition = \"2021\"\n[package.metadata.psibase]\nstack-size = 65536\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"], default-features = false }\nhalf = 0.5\n[[test]]\nname = \"smoke\"\n";
    let bytes = wire::cargo(&field(written.as_bytes()));
    let mut reply = Reply::of(&bytes);
    assert!(reply.tag());
    let tree = value(&mut reply);
    assert!(reply.ended());
    let text = |text: &str| Value::Text(text.to_string());
    let table = |members: Vec<(&str, Value)>| {
        Value::Table(
            members
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    };
    assert_eq!(
        tree,
        table(vec![
            (
                "package",
                table(vec![
                    ("name", text("shop")),
                    ("edition", text("2021")),
                    (
                        "metadata",
                        table(vec![(
                            "psibase",
                            table(vec![("stack-size", Value::Number(65536.0))])
                        )])
                    ),
                ])
            ),
            (
                "dependencies",
                table(vec![
                    (
                        "serde",
                        table(vec![
                            ("version", text("1")),
                            ("features", Value::Array(vec![text("derive")])),
                            ("default-features", Value::Bool(false)),
                        ])
                    ),
                    ("half", Value::Number(0.5)),
                ])
            ),
            (
                "test",
                Value::Array(vec![table(vec![("name", text("smoke"))])])
            ),
        ])
    );

    // what it refuses: a tag that is 0, the line, and the words with
    // the line before them
    let refused = |asked: &[u8]| {
        let bytes = wire::cargo(asked);
        let mut reply = Reply::of(&bytes);
        assert!(!reply.tag(), "the reply is a tree");
        let answer = (reply.number(), reply.text());
        assert!(reply.ended());
        answer
    };
    let (line, words) = refused(&field(b"[package]\nname = \"x\"\nname = \"y\"\n"));
    assert_eq!(line, 3);
    assert!(words.starts_with("Cargo.toml line 3: "), "{words}");
    // a whole number a script's number cannot hold, and a date
    for written in [
        "[package]\nbig = 9007199254740992\n",
        "[package]\nday = 2026-01-01\n",
    ] {
        assert_eq!(
            refused(&field(written.as_bytes())),
            (
                2,
                "Cargo.toml line 2: unsupported Cargo metadata value".to_string()
            )
        );
    }
    // (the largest whole number such a number holds is taken)
    let bytes = wire::cargo(&field(b"big = 9007199254740991\n"));
    let mut reply = Reply::of(&bytes);
    assert!(reply.tag());
    assert_eq!(
        value(&mut reply),
        table(vec![("big", Value::Number(9007199254740991.0))])
    );
}

/// What `cargo` is asked with is the file's bytes and their length, and
/// nothing after them; and the bytes are text.
#[test]
fn cargo_is_asked_with_one_text() {
    let refused = |asked: &[u8]| {
        let bytes = wire::cargo(asked);
        let mut reply = Reply::of(&bytes);
        assert!(!reply.tag(), "the reply is a tree");
        (reply.number(), reply.text())
    };
    let malformed = (1, "Cargo.toml line 1: malformed reader input".to_string());
    assert_eq!(refused(&[]), malformed);
    assert_eq!(refused(&asked("[package]\n", &["a name"])), malformed);
    assert_eq!(
        refused(&field(&[b'\n', b'\n', 0xff])),
        (3, "Cargo.toml line 3: expected UTF-8".to_string())
    );
}
