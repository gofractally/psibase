//! The reader of an app's description (gofractally/psibase#3422): an
//! app's source project is described in ONE small hand-written file,
//! `app.toml`, and a build makes from it the folder that is deployed
//! (`packages/user/Ipfs/APP.md`). This crate is what reads that file, for
//! every build: psibase's own (`rust/app-build`) links it, and the
//! toolkit, which builds in a browser, runs it as a WebAssembly module.
//!
//! ```toml
//! account = "todo"
//!
//! [service]
//! [query]
//! [plugin]
//! [cli]
//! [pages]
//! source = "site"
//! entry = "ui/src/todo.ts"
//!
//! [dependencies]
//! transact = "runs the actions"
//! ```
//!
//! THE FORM. A table's name is the part's kind. A part's language follows
//! from what is in its place: a folder with a `Cargo.toml` is a Rust
//! crate, `.cpp` files are C++. Each kind has a usual folder, so a table
//! is empty unless the part departs from the usual:
//!
//! | table | usual place | becomes |
//! |---|---|---|
//! | `[service]` | `service/` | `server/<project>.wasm`, the account's code |
//! | `[query]` | `query/` | `server/<project>-query.wasm`, the code of `+1` |
//! | `[index.N]` | `index<N>/` | `server/<project>-index<N>.wasm`, the code of `+<N+1>` |
//! | `[validate]` | `validate/` | `server/<project>-validate.wasm`, the code of `+255` |
//! | `[nodelocal]` | `nodelocal/` | `server/nodelocal.wasm`, never deployed |
//! | `[plugin]` | `client-plugin/` | `client/client-plugin.wasm.br` |
//! | `[cli]` | `cli/` | `cli/cli.wasm.br` |
//! | `[pages]` | `site/` | `site/` |
//! | `[module.NAME]` | `modules/NAME/` | `site/NAME.wasm`, nobody's code |
//!
//! AN APP IS ONE PRIMARY ACCOUNT. `account` names it; the sub-accounts
//! are those of the parts in the table above and no table names the code
//! of another account, so a sub-account's name as `account`
//! (`tickets+255`) is refused. A program of another primary account is
//! an app of its own, with its own description.
//!
//! `<project>` is the project's name, which is the account's unless the
//! description says another at the top (`name = "auth-any-cpp"`): a second
//! project that is built into the same account's code says one, so that
//! the two projects' files differ in name as they do in bytes. Which
//! account a file is the code of is said by `psibase.json` alone.
//!
//! A part's keys: `source` (its place, when not the usual one: a crate's
//! folder, a folder of `.cpp` files, or one `.cpp` file) and, for C++
//! only, `uses` (its libraries, by name) and `stack-size` (bytes). A Rust
//! part says both in its own `Cargo.toml`, so they are refused here.
//!
//! A WASM FOR THE PAGE IS `[module.NAME]`. There are two ways to have
//! one, and a table says one of them. It is BUILT from source of the
//! app: its place is `modules/NAME/` unless `source` says another, its
//! language follows from its place as a part's does, and a C++ one takes
//! `uses` and `stack-size`. Or it is a file that is NOT BUILT HERE,
//! named by `handle` (the handle the file store gives the wasm file,
//! held to the shape of one) with `locations` if wished, as a library's
//! archive is. Either way it becomes `site/NAME.wasm`: it is nobody's
//! code, it has no schema, and `psibase.json` does not name it. The name
//! is small letters, digits and hyphens, and an app that has a module
//! has `[pages]`.
//!
//! A library named in `uses` is a folder `libraries/<name>/` of the
//! project, which needs no entry, or an outside one, which gets one table
//! `[lib.<name>]`: `handle`, `locations`, and only where it departs
//! from the usual layout `include`, `include-as`, `sources`, `defines`.
//!
//! AN OUTSIDE LIBRARY IS NAMED BY THE HANDLE OF ITS ARCHIVE. `handle` is
//! the handle the file store gives the library's archive (a gzipped tar
//! with one top folder), as `psibase files id <archive>` prints it: 59
//! characters that begin with `bafkrei` (a file of one chunk) or
//! `bafybei` (a larger one). The handle names the bytes and holds an
//! archive to them, wherever it was had from. `locations` is optional:
//! the addresses the archive's bytes may be had from, in the order
//! written. A repository's commit is not named: the archive of a commit
//! is a file like any other, and its address is one location. The keys
//! `git`, `commit` and `sha256`, which named a commit and the hash of
//! its archive, are refused by name.
//!
//! `[pages]`: the pages are a folder TAKEN AS IT IS, are BUNDLED from
//! one file, or both. `source` is a folder whose files are carried as
//! they are; where neither key is written it is the usual `site/`.
//! `entry` is the file the pages' script is bundled from, by its path
//! from the project's folder (`entry = "ui/src/todo.ts"`); the
//! bundling is the toolkit's work. The bundle is put into a page, its
//! SHELL: `index.html` of `source` where the two are written together,
//! and `index.html` of the app's own folder where `entry` stands alone
//! (then no folder is carried, the usual `site/` neither). No build
//! runs a command of the pages' own: the keys `build`
//! and `output`, which named one and where it left the pages, are
//! refused by name. `[pages.scripts]` has a line for each script the
//! site has besides the entry's own: the name it has in the site, a
//! file name that ends in `.js` or `.mjs` with no folder, and the file
//! it is bundled from (`"approve.js" = "ui/src/approve.ts"`). The
//! entry's own script is `app.js` in every build, so no other script
//! takes that name. Besides: `single-page`, and `[pages.policy]`, the
//! lines in which the site's policy is not [`DEFAULT_POLICY`]. A line
//! there is one part of the policy: its name is of letters, digits and
//! hyphens, and its text holds no `;`, no line break and no zero byte.
//!
//! `[dependencies]`: what the app needs on the chain, `account = "why"`:
//! services, and the hosts a page needs (`vault`, `supervisor`), alike.
//! The ones every app needs are written by the build with a sentence of
//! its own ([`App::dependencies`]): `http` where there is a query
//! service, `ipfs`, and `setcode` where there is code. An app that
//! writes a line for one of those three is taken at its word: its
//! sentence stands in place of the build's, and the dependency stays
//! where the build writes it.
//!
//! `[[install]]`: an install step, an action the app's account sends each
//! time the app is installed, after its code is set. The table is written
//! once for each step, at most [`MOST_STEPS`] times, and the steps are
//! done in the order written. `method` names the action. `service` is the
//! account it is sent to, the app's own where the key is left out.
//! `arguments` is a table of the action's arguments by name, where it has
//! any: a text, a whole number, yes or no, and lists and tables of those,
//! at most [`MOST_NESTING`] one inside another. A number that is not
//! whole, a whole number of 2^53 or more either side of nought (a script
//! that reads `psibase.json` cannot hold one), a date and a time are
//! refused there:
//! such an argument is said as a text. A step is at most
//! [`MOST_STEP_BYTES`] bytes as `psibase.json` says it.
//! The sender is the app's account in every step and no key names
//! another, so an app with no account has no step. A step sent to the
//! app's own account, or to a sub-account of it, is sent to code the app
//! has: it is refused where no part of the app is that account's code. A
//! step is done again at the next install: it is written so that doing
//! it twice changes nothing. A step names its method by name: a `method`
//! that begins with `#`, which is how a method's number is written, is
//! refused. Beyond that the reader takes `service` and `method` as texts
//! that are not empty; that one names an account and the other a method
//! is held where `psibase.json` is read for a deploy, by the chain's own
//! rules.
//!
//! HOW LONG. A description is at most [`MOST_DESCRIPTION_BYTES`] bytes,
//! and the `psibase.json` it comes to at most [`MOST_MANIFEST_BYTES`],
//! which is what the App Store reads of one.
//!
//! A key or table that is not known is refused, never passed over.
//! Nothing here is about tests: an app has tests when its folder has the
//! file `tests/web.ts`, and a `tests` table or key is refused like any
//! other that is not known.
//!
//! WHAT THE READER IS GIVEN. It has no folder to look into. [`read`] is
//! given the bytes of `app.toml`, the names of the project's files, and
//! a way to ask for the text of one of them by its name, which it uses
//! for one kind of file: the `Cargo.toml` of a part that is a Rust crate,
//! which names the crate. What it gives back is the app ([`App`]), or
//! what is wrong with the description and on which line ([`Fault`]).
//! [`plan`] says an app in words; [`manifest`] is the `psibase.json` a
//! build writes for it.
//!
//! AS A MODULE the crate is asked and answers in bytes, in the layout
//! that [`wire`] describes: `module.sh` builds it for a browser, with no
//! imports, and `tools/check-wasm-no-imports.py` holds a module to that.
//!
//! A FOLDER IS THERE WHEN A FILE IS BELOW IT. The names are of files; no
//! folder is named, so a folder with no file in it is not there, as it is
//! not in a source archive or in the file store.
//!
//! NOTHING HERE CAN REACH THE MACHINE. The crate is built without the
//! standard library (`no_std`, with `alloc`): what opens a file, runs a
//! program, or reads the environment, the network or the clock is not
//! there to be called, and a line that names it does not compile.

#![no_std]

extern crate alloc;

mod files;
mod manifest;
mod plan;
pub mod wire;

pub use manifest::manifest;
pub use plan::{plan, schema_file};

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;
use files::Files;
use toml_edit::{ImDocument, Item, TableLike, Value};

/// The description's file name, in the project's folder.
pub const DESCRIPTION: &str = "app.toml";

/// Where a project keeps libraries of its own: `libraries/<name>/`.
pub const LIBRARIES: &str = "libraries";

/// A project's own headers, which every C++ part of it is given unasked.
pub const OWN_HEADERS: &str = "include";

/// The files of a project that go into the folder as they are.
pub const CARRIED: &[&str] = &["profile.json", "terms-of-service.md", "appstore"];

/// The content policy of every app's pages, one part a line. An app
/// changes it a part at a time under `[pages.policy]`.
pub const DEFAULT_POLICY: &[(&str, &str)] = &[
    ("default-src", "'self'"),
    ("script-src", "'self'"),
    ("style-src", "'self' 'unsafe-inline'"),
    ("img-src", "'self' data:"),
    ("font-src", "'self'"),
    ("connect-src", "'self'"),
    ("frame-src", "supervisor.{{root}} vault.{{root}}"),
    ("frame-ancestors", "'self' home.{{root}}"),
    ("base-uri", "'none'"),
    ("form-action", "'self'"),
    ("object-src", "'none'"),
];

/// What is wrong with a description: the line, and in words what is
/// there and what to write instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// The line of `app.toml` (from 1). None: the fault is of the whole file.
    pub line: Option<usize>,
    pub text: String,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{DESCRIPTION} line {line}: {}", self.text),
            None => write!(f, "{DESCRIPTION}: {}", self.text),
        }
    }
}

impl core::error::Error for Fault {}

/// Whether `c` does something where it is printed other than be shown:
/// it moves the cursor, ends the line or turns the reading order. Such a
/// character is written as its number wherever the reader writes a text,
/// in what it says to a person and in `psibase.json`.
pub(crate) fn moves(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061c}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
        )
}

/// `text` as a terminal can be given it: a character that [`moves`] is
/// written as its number (`\u{1b}`).
pub(crate) fn shown(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if moves(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether a script's number says `whole` exactly: under 2^53 either side
/// of nought.
pub(crate) fn a_script_says(whole: i64) -> bool {
    whole.unsigned_abs() < 1 << 53
}

fn fault<T>(line: Option<usize>, text: impl Into<String>) -> Result<T, Fault> {
    Err(Fault {
        line,
        text: shown(&text.into()),
    })
}

/// A part's kind. The order is the order of a plan and of `psibase.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Service,
    Query,
    /// An index service, numbered from 1 to 252.
    Index(u8),
    Validate,
    NodeLocal,
    Plugin,
    Cli,
}

impl Role {
    /// The table's name in `app.toml`.
    pub fn table(&self) -> String {
        match self {
            Role::Service => "service".into(),
            Role::Query => "query".into(),
            Role::Index(n) => format!("index.{n}"),
            Role::Validate => "validate".into(),
            Role::NodeLocal => "nodelocal".into(),
            Role::Plugin => "plugin".into(),
            Role::Cli => "cli".into(),
        }
    }

    /// Where the part is when its table does not say.
    pub fn usual_source(&self) -> String {
        match self {
            Role::Index(n) => format!("index{n}"),
            Role::Plugin => "client-plugin".into(),
            other => other.table(),
        }
    }

    /// The name of the part's module in the folder of what is built.
    pub fn built(&self) -> String {
        match self {
            Role::Index(n) => format!("index{n}.wasm"),
            other => format!("{}.wasm", other.table()),
        }
    }

    /// The account the file is the code of, as `psibase.json` says it:
    /// `""` the app's own, `"+1"` its query service, and so on. None: a
    /// deploy sets no code from this part.
    pub fn code_of(&self) -> Option<String> {
        match self {
            Role::Service => Some(String::new()),
            Role::Query => Some("+1".into()),
            Role::Index(n) => Some(format!("+{}", u16::from(*n) + 1)),
            Role::Validate => Some("+255".into()),
            Role::NodeLocal | Role::Plugin | Role::Cli => None,
        }
    }
}

/// What a part is written in, which its files say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Language {
    /// An ordinary crate: its `Cargo.toml` names it and holds its crates.
    /// `package` is the crate's name; it is empty where the reader was
    /// given no text to read it from (the module's `plan`: [`wire`]).
    Rust { package: String },
    /// The `.cpp` files that are built, by their path in the project.
    Cpp { sources: Vec<String> },
}

/// One part of the app: one wasm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub role: Role,
    /// Its place in the project: a folder, or one `.cpp` file.
    pub source: String,
    pub language: Language,
    /// The libraries it names (C++ only), in the order written.
    pub uses: Vec<String>,
    /// Its stack, in bytes (C++ only). None: the usual one.
    pub stack_size: Option<u32>,
    /// The project's own headers, given unasked to a C++ part where the
    /// project has the folder [`OWN_HEADERS`].
    pub own_headers: Option<String>,
}

/// A wasm for the page: `[module.NAME]`. It is nobody's code: no deploy
/// sets it, it has no schema, and `psibase.json` does not name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub made: Made,
}

impl Module {
    /// The file of the folder to deploy that the module becomes.
    pub fn file(&self) -> String {
        format!("site/{}.wasm", self.name)
    }
}

/// The two ways to have a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Made {
    /// Built from source of the app, as a part is ([`Unit`]).
    Built {
        /// Its place in the project: a folder, or one `.cpp` file.
        source: String,
        language: Language,
        /// The libraries it names (C++ only), in the order written.
        uses: Vec<String>,
        /// Its stack, in bytes (C++ only). None: the usual one.
        stack_size: Option<u32>,
        /// The project's own headers, as a C++ part is given them.
        own_headers: Option<String>,
    },
    /// Not built here: a wasm file, named by the handle the file store
    /// gives its bytes, which a build has to have and carries as it is.
    Carried {
        handle: String,
        /// Where the file's bytes may be had, in the order written.
        locations: Vec<String>,
    },
}

/// A library a C++ part uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    pub name: String,
    pub origin: Origin,
    /// The parts that use it.
    pub used_by: Vec<Role>,
    /// The modules that use it, by their names.
    pub used_by_modules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// A folder of the project: `libraries/<name>/`.
    Project { folder: String },
    /// An archive, named by the handle the file store gives its bytes.
    Outside {
        /// The archive's handle: the text of a content id, 59 characters.
        handle: String,
        /// Where the archive's bytes may be had, in the order written.
        /// None is named: whoever builds has them otherwise.
        locations: Vec<String>,
        /// Its headers, in its own tree (`include` unless it says).
        include: String,
        /// The name its headers are asked for under (`<name/...>`).
        /// None: they are asked for as they lie in `include`.
        include_as: Option<String>,
        /// Its sources, in its own tree. None: every `.c` and `.cpp` file
        /// under `src/`.
        sources: Option<Vec<String>>,
        defines: Vec<String>,
    },
}

/// The app's pages: a folder taken as it is, a bundle made from one
/// file, or both. A description that is read says at least one of
/// `source` and `entry`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pages {
    /// The folder whose files are carried as they are. None: nothing is
    /// carried, and the pages are the bundle made from `entry`.
    pub source: Option<String>,
    /// The file the pages' script is bundled from, by its path in the
    /// project. The toolkit bundles it. None: the pages are the files of
    /// `source` and no more.
    pub entry: Option<String>,
    /// The scripts the site has besides the entry's own, in the order
    /// written. The toolkit bundles each.
    pub scripts: Vec<Script>,
    pub single_page: bool,
    /// The site's content policy, on one line.
    pub policy: String,
}

/// A script the site has besides the entry's own: a line of
/// `[pages.scripts]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// The name it has in the site: `site/<name>`.
    pub name: String,
    /// The file it is bundled from, by its path in the project.
    pub file: String,
}

/// The name every build gives the script that is bundled from the
/// pages' entry: `site/app.js`. No line of `[pages.scripts]` takes it.
pub const ENTRY_SCRIPT: &str = "app.js";

impl Pages {
    /// The page a bundle is put into, by its path in the project:
    /// `index.html` of `source`, or of the app's own folder where there
    /// is no `source`. None: the pages have no `entry`, so no bundle.
    pub fn shell(&self) -> Option<String> {
        self.entry.as_ref()?;
        Some(within(self.source.as_deref().unwrap_or("."), "index.html"))
    }
}

/// A service the app needs on the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub account: String,
    pub reason: String,
    /// The build wrote it, sentence and all: `app.toml` does not name
    /// it.
    pub by_build: bool,
}

/// The most install steps an app has.
pub const MOST_STEPS: usize = 16;

/// The most bytes one install step comes to, as `psibase.json` says it.
pub const MOST_STEP_BYTES: usize = 4096;

/// The most lists and tables, one inside another, among the arguments of
/// an install step.
pub const MOST_NESTING: usize = 8;

/// The most bytes a description is.
pub const MOST_DESCRIPTION_BYTES: usize = 64 * 1024;

/// The most bytes the `psibase.json` of a description comes to. It is
/// what the App Store reads of one: `MAX_MANIFEST` of
/// `packages/user/AppStore/query-service/src/listing.rs`, and
/// `tests/store.rs` holds the two to one number.
pub const MOST_MANIFEST_BYTES: usize = 16 * 1024;

/// An install step: an action the app's account sends each time the app
/// is installed. One `[[install]]` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// The account the action is sent to.
    pub service: String,
    pub method: String,
    /// The action's arguments by name, in the order written.
    pub arguments: Vec<(String, Argument)>,
}

/// A value among a step's arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Argument {
    Text(String),
    Whole(i64),
    Bool(bool),
    List(Vec<Argument>),
    /// Members by name, in the order written.
    Table(Vec<(String, Argument)>),
}

/// An app as its description and its project's files say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The account it runs as. None only for an app with no code.
    pub account: Option<String>,
    /// The project's name, where the description says one: what the code
    /// files are named for in place of the account.
    pub name: Option<String>,
    /// Its parts, in the order of [`Role`].
    pub units: Vec<Unit>,
    /// The wasms for its pages, in the order of their names.
    pub modules: Vec<Module>,
    /// The libraries its C++ parts and modules use, in the order first
    /// named.
    pub libraries: Vec<Library>,
    pub pages: Option<Pages>,
    /// What it needs on the chain: first what the build writes for every
    /// app (`http` where there is a query service, `ipfs`, `setcode`
    /// where there is code), each with the build's sentence unless
    /// `app.toml` says its own; then what else `app.toml` names, in its
    /// order.
    pub dependencies: Vec<Dependency>,
    /// Which of [`CARRIED`] the project has.
    pub carried: Vec<String>,
    /// Its install steps, in the order written.
    pub install: Vec<Step>,
}

impl App {
    /// The project's name: the one the description says, or the
    /// account's. None only for an app with no code.
    pub fn project(&self) -> Option<&str> {
        self.name.as_deref().or(self.account.as_deref())
    }

    /// The file of the folder to deploy that a part becomes. A code file
    /// is named for the project, then its kind; the others have one name
    /// in every app.
    pub fn file(&self, role: Role) -> String {
        // (an app with code has an account: `read` takes none without)
        let project = self.project().unwrap_or_default();
        match role {
            Role::Service => format!("server/{project}.wasm"),
            Role::Query => format!("server/{project}-query.wasm"),
            Role::Index(n) => format!("server/{project}-index{n}.wasm"),
            Role::Validate => format!("server/{project}-validate.wasm"),
            Role::NodeLocal => NODE_LOCAL.into(),
            Role::Plugin => "client/client-plugin.wasm.br".into(),
            Role::Cli => "cli/cli.wasm.br".into(),
        }
    }

    /// The account a part's file is set as the code of, by its whole
    /// name: the app's own for `[service]`, `<account>+1` for `[query]`,
    /// `+<N+1>` for `[index.N]`, `+255` for `[validate]`. It is the
    /// account the part is compiled as, which its schema names: a build
    /// holds the schema to it. None: the part is nobody's code.
    pub fn set_as(&self, role: Role) -> Option<String> {
        let sub = role.code_of()?;
        Some(format!("{}{sub}", self.account.as_deref()?))
    }

    /// The files that are set as code, and the account each is the code
    /// of (`psibase.json`'s `code`).
    pub fn code(&self) -> Vec<(String, String)> {
        self.units
            .iter()
            .filter_map(|unit| Some((self.file(unit.role), unit.role.code_of()?)))
            .collect()
    }
}

/// The file of the part that runs on a node, in every app.
const NODE_LOCAL: &str = "server/nodelocal.wasm";

/// What can be part of a file's name: every account's name can.
const NAMES_A_FILE: &str =
    "small letters, digits and hyphens, not beginning or ending with a hyphen";

fn names_a_file(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('-')
        && !text.ends_with('-')
        && text
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// Reads a description and holds it to the project's files.
///
/// `description`: the bytes of the project's `app.toml`. `names`: every
/// file of the project, by its path from the project's folder with `/`
/// between the names (`service/src/lib.rs`), in any order. `text_of`: the
/// bytes of the file of that name, or None where they cannot be had; the
/// reader asks it for the `Cargo.toml` of each part that is a Rust crate,
/// and for nothing else.
pub fn read<'a>(
    description: &[u8],
    names: impl IntoIterator<Item = &'a str>,
    text_of: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<App, Fault> {
    read_given(description, names, Some(text_of))
}

/// As [`read`], given the names alone. No text can be asked for, so a
/// Rust part's crate is not named: its `package` is empty. The module's
/// `plan` reads so, for what it is asked with has no place for a text.
pub(crate) fn read_names<'a>(
    description: &[u8],
    names: impl IntoIterator<Item = &'a str>,
) -> Result<App, Fault> {
    read_given(description, names, None)
}

fn read_given<'a>(
    description: &[u8],
    names: impl IntoIterator<Item = &'a str>,
    text_of: Option<&dyn Fn(&str) -> Option<Vec<u8>>>,
) -> Result<App, Fault> {
    if description.len() > MOST_DESCRIPTION_BYTES {
        return fault(
            None,
            format!(
                "it is {} bytes, and a description is at most {MOST_DESCRIPTION_BYTES}",
                description.len()
            ),
        );
    }
    let text = core::str::from_utf8(description).map_err(|not| Fault {
        line: Some(lines_before(&description[..not.valid_up_to()]) + 1),
        text: "it is not UTF-8 text".to_string(),
    })?;
    let files = Files::new(names)?;
    Reader {
        files: &files,
        text_of,
        text,
        breaks: text.match_indices('\n').map(|(at, _)| at).collect(),
        used: Vec::new(),
    }
    .read()
}

/// How many lines end in `bytes`.
fn lines_before(bytes: &[u8]) -> usize {
    bytes.iter().filter(|byte| **byte == b'\n').count()
}

/// The file `name` of `folder`, by its path in the project. (The
/// project's own folder is `.`.)
fn within(folder: &str, name: &str) -> String {
    match folder {
        "." => name.to_string(),
        folder => format!("{folder}/{name}"),
    }
}

/// A `[lib.<name>]` table as written, before any part is held to it.
struct Table {
    name: String,
    line: Option<usize>,
    origin: Origin,
}

/// What names a library in its `uses`: a part, or a module.
#[derive(Clone)]
enum User {
    Part(Role),
    Module(String),
}

impl User {
    /// The table's name in `app.toml`.
    fn table(&self) -> String {
        match self {
            User::Part(role) => role.table(),
            User::Module(name) => format!("module.{name}"),
        }
    }
}

/// What is built from source of the app, as its table and its place say
/// it: a part, or a module.
struct Built {
    source: String,
    language: Language,
    uses: Vec<String>,
    stack_size: Option<u32>,
    own_headers: Option<String>,
}

/// A table's key as it was read: the value, and its line.
type Written<T> = Option<(T, Option<usize>)>;

/// An install step as it was read: the service where it names one, the
/// method, the arguments, and its line.
type WrittenStep = (
    Option<String>,
    String,
    Vec<(String, Argument)>,
    Option<usize>,
);

struct Reader<'a> {
    files: &'a Files<'a>,
    /// None: there is no text to ask for.
    text_of: Option<&'a dyn Fn(&str) -> Option<Vec<u8>>>,
    text: &'a str,
    /// Where each line of `text` ends.
    breaks: Vec<usize>,
    /// A table's `uses`: the part or module, the line, the names.
    used: Vec<(User, Option<usize>, Vec<String>)>,
}

/// What is written in place of the pages' own command, as a fault says
/// it of each of the two keys that left.
const PAGES_INSTEAD: &str = "Write the file the pages are bundled from (entry = \"ui/src/main.ts\"), which the toolkit bundles, or name a folder of pages that are taken as they are (source = \"...\")";

/// What is written in place of a repository's commit and the hash of its
/// archive, as a fault says it of each of the three keys that left.
const LIBRARY_INSTEAD: &str = "Write the handle of the library's archive, as `psibase files id` prints it (handle = \"bafy...\"), and where the archive's bytes are to be had (locations = [\"https://...\"])";

/// The tables and keys of a description, as a fault names them.
const SAYS: &str = "account, name, [service], [query], [index.N], [validate], [nodelocal], \
                    [plugin], [cli], [pages], [module.NAME], [lib.NAME], [dependencies], \
                    [[install]]";

impl Reader<'_> {
    fn read(mut self) -> Result<App, Fault> {
        let doc = ImDocument::parse(self.text).map_err(|e| self.not_toml(&e))?;
        let root = doc.as_table();

        let mut account = None;
        let mut account_line = None;
        let mut project: Option<(String, Option<usize>)> = None;
        let mut units: Vec<(Unit, Option<usize>)> = Vec::new();
        let mut modules: Vec<(Module, Option<usize>)> = Vec::new();
        let mut tables = Vec::new();
        let mut pages = None;
        let mut written = Vec::new();
        let mut steps = Vec::new();
        for (name, item) in root.iter() {
            let line = self.line_of(root, name);
            match name {
                "account" => match item.as_str() {
                    Some(text) if text.contains('+') => {
                        return fault(line, format!("`account` is a primary account's name, and `{text}` is a sub-account: an app has its sub-accounts through its parts ([query] is +1, [index.N] is +<N+1>, [validate] is +255)"));
                    }
                    Some(text) if !text.is_empty() => {
                        account = Some(text.to_string());
                        account_line = line;
                    }
                    _ => {
                        return fault(
                            line,
                            "`account` is the account's name in quotes: account = \"todo\"",
                        )
                    }
                },
                "name" => match item.as_str() {
                    Some(text) if names_a_file(text) => project = Some((text.to_string(), line)),
                    _ => return fault(line, format!("`name` is the project's name in quotes: {NAMES_A_FILE} (name = \"auth-any-cpp\")")),
                },
                "service" => units.push((self.unit(Role::Service, item, line)?, line)),
                "query" => units.push((self.unit(Role::Query, item, line)?, line)),
                "validate" => units.push((self.unit(Role::Validate, item, line)?, line)),
                "nodelocal" => units.push((self.unit(Role::NodeLocal, item, line)?, line)),
                "plugin" => units.push((self.unit(Role::Plugin, item, line)?, line)),
                "cli" => units.push((self.unit(Role::Cli, item, line)?, line)),
                "index" => {
                    let Some(table) = item.as_table_like() else {
                        return fault(
                            line,
                            "an index service is a table with its number: [index.1]",
                        );
                    };
                    for (number, item) in table.iter() {
                        let line = self.line_of(table, number).or(line);
                        let n = number
                            .parse::<u8>()
                            .ok()
                            .filter(|n| (1..=252).contains(n) && number == n.to_string());
                        let Some(n) = n else {
                            return fault(line, format!("[index.{number}] is not an index service: they are numbered from 1 to 252 ([index.1], [index.2] ...)"));
                        };
                        units.push((self.unit(Role::Index(n), item, line)?, line));
                    }
                }
                "pages" => pages = Some(self.pages(item, line)?),
                "module" => {
                    let Some(table) = item.as_table_like() else {
                        return fault(line, "a module is a table with its name: [module.NAME]");
                    };
                    for (name, item) in table.iter() {
                        let line = self.line_of(table, name).or(line);
                        modules.push((self.module(name, item, line)?, line));
                    }
                }
                "lib" => {
                    let Some(table) = item.as_table_like() else {
                        return fault(
                            line,
                            "an outside library is a table with its name: [lib.NAME]",
                        );
                    };
                    for (name, item) in table.iter() {
                        let line = self.line_of(table, name).or(line);
                        tables.push(self.library(name, item, line)?);
                    }
                }
                "dependencies" => written = self.dependencies(item, line)?,
                "install" => steps = self.install(item, line)?,
                other => {
                    // (what is often looked for here, and where it is)
                    let besides = match other {
                        "tests" => ". An app's tests are the file tests/web.ts; nothing here describes them",
                        _ => "",
                    };
                    return fault(line, format!("`{other}` is not something an {DESCRIPTION} says. What it can say: {SAYS}{besides}"));
                }
            }
        }

        units.sort_by_key(|(unit, _)| unit.role);
        if let (None, Some((module, line))) = (&pages, modules.first()) {
            return fault(
                *line,
                format!(
                    "[module.{}] becomes a file of the site, and the app has no [pages]",
                    module.name
                ),
            );
        }
        modules.sort_by(|(a, _), (b, _)| a.name.cmp(&b.name));
        // (no source is built into two things: the parts, then the modules)
        let mut built: Vec<(String, &str, &Language, Option<usize>)> = units
            .iter()
            .map(|(unit, line)| {
                (
                    unit.role.table(),
                    unit.source.as_str(),
                    &unit.language,
                    *line,
                )
            })
            .collect();
        for (module, line) in &modules {
            if let Made::Built {
                source, language, ..
            } = &module.made
            {
                built.push((
                    format!("module.{}", module.name),
                    source.as_str(),
                    language,
                    *line,
                ));
            }
        }
        self.one_source_each(&built)?;
        let units: Vec<Unit> = units.into_iter().map(|(unit, _)| unit).collect();
        let modules: Vec<Module> = modules.into_iter().map(|(module, _)| module).collect();
        if units.is_empty() && pages.is_none() {
            return fault(None, "the app has no part: write at least one of [service], [query], [plugin], [cli], [pages]");
        }
        let libraries = self.libraries(tables)?;

        let name_line = project.as_ref().and_then(|(_, line)| *line);
        let mut app = App {
            account,
            name: project.map(|(name, _)| name),
            units,
            modules,
            libraries,
            pages,
            dependencies: Vec::new(),
            carried: CARRIED
                .iter()
                .filter(|name| self.files.exists(name))
                .map(|name| name.to_string())
                .collect(),
            install: Vec::new(),
        };
        if app.account.is_none() && !app.code().is_empty() {
            return fault(None, "an app with code says which account it runs as: write account = \"...\" at the top");
        }
        self.names_its_code(&app, account_line, name_line)?;
        app.dependencies = by_build(&app);
        for (account, reason, _) in written {
            // (the app's own sentence for one the build writes stands in
            // place of the build's, where the build writes it)
            match app
                .dependencies
                .iter_mut()
                .find(|d| d.by_build && d.account == account)
            {
                Some(its) => {
                    its.reason = reason;
                    its.by_build = false;
                }
                None => app.dependencies.push(Dependency {
                    account,
                    reason,
                    by_build: false,
                }),
            }
        }
        for (service, method, arguments, line) in steps {
            let Some(account) = &app.account else {
                return fault(line, "an install step is sent by the app's account, and this app has none: write account = \"...\" at the top");
            };
            let step = Step {
                service: service.unwrap_or_else(|| account.clone()),
                method,
                arguments,
            };
            let own = step
                .service
                .strip_prefix(account.as_str())
                .filter(|sub| sub.is_empty() || sub.starts_with('+'));
            if own.is_some_and(|sub| !app.code().iter().any(|(_, of)| of == sub)) {
                return fault(line, format!("this install step is sent to {}, which is read as an account of this app, and no part of the app is that account's code ([service] is the app's own account, [query] is +1, [index.N] is +<N+1>, [validate] is +255)", step.service));
            }
            let bytes = manifest::step_bytes(&step);
            if bytes > MOST_STEP_BYTES {
                return fault(line, format!("this install step comes to {bytes} bytes as psibase.json says it, and a step is at most {MOST_STEP_BYTES}"));
            }
            app.install.push(step);
        }
        let bytes = manifest::manifest(&app).len();
        if bytes > MOST_MANIFEST_BYTES {
            return fault(None, format!("the psibase.json of this description comes to {bytes} bytes, and one is at most {MOST_MANIFEST_BYTES}, which is what the App Store reads of it. What makes it long: the pages' policy, the reasons of [dependencies] and the [[install]] steps"));
        }
        Ok(app)
    }

    /// The project's name is part of each code file's name.
    fn names_its_code(
        &self,
        app: &App,
        account_line: Option<usize>,
        name_line: Option<usize>,
    ) -> Result<(), Fault> {
        if app.code().is_empty() {
            return match &app.name {
                Some(_) => fault(name_line, "`name` names the app's code files, and this app has no code. Take the line out"),
                None => Ok(()),
            };
        }
        let project = app.project().unwrap_or_default();
        let line = if app.name.is_some() {
            name_line
        } else {
            account_line
        };
        if !names_a_file(project) {
            // (a name that is written was held to this where it was read)
            return fault(line, format!("the app's code files are named for its account, and `{project}` cannot be part of a file's name: {NAMES_A_FILE}"));
        }
        if app.file(Role::Service) == NODE_LOCAL {
            return fault(line, format!("the project cannot be named `{project}`: {NODE_LOCAL} is the file of the part that runs on a node. Say another name for the project: name = \"...\""));
        }
        Ok(())
    }

    // ---- where a thing is in the file ------------------------------------

    fn line(&self, span: Option<Range<usize>>) -> Option<usize> {
        span.map(|span| self.breaks.partition_point(|at| *at < span.start) + 1)
    }

    /// The line `key` of `table` is written on.
    fn line_of(&self, table: &dyn TableLike, key: &str) -> Option<usize> {
        let (key, item) = table.get_key_value(key)?;
        self.line(key.span()).or_else(|| self.line(item.span()))
    }

    fn not_toml(&self, error: &toml_edit::TomlError) -> Fault {
        let line = self.line(error.span());
        let message = error.message();
        // The parser's words for a table or a key that is there twice.
        if let Some(name) = message
            .split("duplicate key `")
            .nth(1)
            .and_then(|rest| rest.split('`').next())
            .map(|name| name.trim_matches('"'))
        {
            return Fault {
                line,
                text: shown(&format!("`{name}` is written twice: an app has one of each part, and a table has each key once. Put everything of it in one place")),
            };
        }
        Fault {
            line,
            text: shown(&format!(
                "this is not TOML ({})",
                message.lines().collect::<Vec<_>>().join("; ")
            )),
        }
    }

    // ---- a part ----------------------------------------------------------

    fn unit(&mut self, role: Role, item: &Item, line: Option<usize>) -> Result<Unit, Fault> {
        let name = role.table();
        let Some(table) = item.as_table_like() else {
            return fault(line, format!("`{name}` is a table: write [{name}] on a line of its own, and its keys under it"));
        };
        let mut source = None;
        let mut uses = None;
        let mut stack_size = None;
        for (key, value) in table.iter() {
            let line = self.line_of(table, key).or(line);
            match key {
                "source" => source = Some((self.place(value, line, &format!("[{name}] source"))?, line)),
                "uses" => uses = Some((strings(value, line, &format!("[{name}] uses"))?, line)),
                "stack-size" => stack_size = Some((bytes_of_a_stack(value, line, &name)?, line)),
                "sources" => return fault(line, format!("[{name}] cannot list `sources`: every .cpp file in a part's place is built, and a Rust crate's sources are Cargo's to find. Take the line out; `source` names the place")),
                other => return fault(line, format!("[{name}] has no key `{other}`. A part's keys are: source, uses, stack-size")),
            }
        }
        let built = self.built(
            User::Part(role),
            &role.usual_source(),
            source,
            uses,
            stack_size,
            line,
        )?;
        Ok(Unit {
            role,
            own_headers: built.own_headers,
            source: built.source,
            language: built.language,
            uses: built.uses,
            stack_size: built.stack_size,
        })
    }

    /// What a table that is built from source comes to: its place (the
    /// one written, else the usual one), the language the place says,
    /// and the keys that are for C++ alone held to that.
    fn built(
        &mut self,
        user: User,
        usual: &str,
        source: Written<String>,
        uses: Written<Vec<String>>,
        stack_size: Written<u32>,
        line: Option<usize>,
    ) -> Result<Built, Fault> {
        let name = user.table();
        let (source, language) = match source {
            Some((source, line)) => {
                if !self.files.exists(&source) {
                    return fault(line, format!("[{name}] names `{source}`, which does not exist. The usual place is `{usual}/`"));
                }
                let language = self.language(&name, &source, line)?;
                (source, language)
            }
            None => {
                let source = usual.to_string();
                if !self.files.is_dir(&source) {
                    return fault(line, format!("[{name}] has no `source`, and its usual place `{source}/` does not exist. Make the folder, name another with source = \"...\", or take [{name}] out"));
                }
                let language = self.language(&name, &source, line)?;
                (source, language)
            }
        };

        let rust = matches!(language, Language::Rust { .. });
        if let (true, Some((_, line))) = (rust, &uses) {
            return fault(*line, format!("[{name}] is a Rust crate ({source}/Cargo.toml), so `uses` is not written here: its libraries are the crates in its Cargo.toml"));
        }
        if let (true, Some((_, line))) = (rust, &stack_size) {
            return fault(*line, format!("[{name}] is a Rust crate, so `stack-size` is not written here: it is said once, in {source}/Cargo.toml, under [package.metadata.psibase]"));
        }
        let uses = match uses {
            Some((names, line)) => {
                self.used.push((user, line, names.clone()));
                names
            }
            None => Vec::new(),
        };
        Ok(Built {
            own_headers: (!rust && self.files.is_dir(OWN_HEADERS)).then(|| OWN_HEADERS.to_string()),
            source,
            language,
            uses,
            stack_size: stack_size.map(|(bytes, _)| bytes),
        })
    }

    // ---- a wasm for the page ----------------------------------------------

    fn module(&mut self, name: &str, item: &Item, line: Option<usize>) -> Result<Module, Fault> {
        if !names_a_file(name) {
            return fault(line, format!("[module.{name}] is not a module's name: {NAMES_A_FILE} (it becomes site/<name>.wasm)"));
        }
        let table_name = format!("module.{name}");
        let Some(table) = item.as_table_like() else {
            return fault(line, format!("`{table_name}` is a table: write [{table_name}] on a line of its own, and its keys under it"));
        };
        let what = |key: &str| format!("[{table_name}] {key}");
        let (mut source, mut uses, mut stack_size) = (None, None, None);
        let (mut handle, mut locations) = (None, None);
        for (key, value) in table.iter() {
            let line = self.line_of(table, key).or(line);
            match key {
                "source" => source = Some((self.place(value, line, &what(key))?, line)),
                "uses" => uses = Some((strings(value, line, &what(key))?, line)),
                "stack-size" => stack_size = Some((bytes_of_a_stack(value, line, &table_name)?, line)),
                "handle" => {
                    let text = string(value, line, &what(key))?;
                    if !a_handle(&text) {
                        return fault(line, format!("[{table_name}] handle is a handle of the file store, as `psibase files id` prints one: 59 characters that begin with bafkrei or bafybei; `{text}` is not one"));
                    }
                    handle = Some((text, line));
                }
                "locations" => locations = Some((strings(value, line, &what(key))?, line)),
                other => return fault(line, format!("[{table_name}] has no key `{other}`. A module's keys are: source, uses, stack-size where it is built from source of the app; handle, locations where it is not built here")),
            }
        }
        let made = match (source, handle) {
            (Some((_, of_source)), Some((_, of_handle))) => {
                // (the line of the one that is written second)
                return fault(of_source.max(of_handle), format!("[{table_name}] has both `source` and `handle`. There are two ways to have a module: it is built from source of the app (`source`, or its usual place modules/{name}/), or it is a file that is not built here, named by its handle (`handle`, and `locations` if wished). Take one of the two out"));
            }
            (None, Some((handle, _))) => {
                let of_a_built_one = [
                    ("uses", uses.as_ref().map(|(_, line)| *line)),
                    ("stack-size", stack_size.as_ref().map(|(_, line)| *line)),
                ];
                for (key, written) in of_a_built_one {
                    if let Some(line) = written {
                        return fault(line, format!("[{table_name}] is named by its handle, a file that is not built here, so `{key}` is not written: it is for a module built from C++ source of the app"));
                    }
                }
                Made::Carried {
                    handle,
                    locations: locations.map(|(them, _)| them).unwrap_or_default(),
                }
            }
            (source, None) => {
                if let Some((_, line)) = locations {
                    return fault(line, format!("[{table_name}] has `locations` and no `handle`: locations say where the file that a handle names is to be had"));
                }
                let built = self.built(
                    User::Module(name.to_string()),
                    &format!("modules/{name}"),
                    source,
                    uses,
                    stack_size,
                    line,
                )?;
                Made::Built {
                    source: built.source,
                    language: built.language,
                    uses: built.uses,
                    stack_size: built.stack_size,
                    own_headers: built.own_headers,
                }
            }
        };
        Ok(Module {
            name: name.to_string(),
            made,
        })
    }

    /// A place of the project, as written: a path within it. It is
    /// taken without a stroke after it and without the names that are
    /// `.`, which is how the project's files are named; the project's
    /// own folder is `.`.
    fn place(&self, item: &Item, line: Option<usize>, what: &str) -> Result<String, Fault> {
        let Some(text) = item.as_str() else {
            return fault(line, format!("{what} is a place in quotes: \"src\""));
        };
        let path = text.trim_end_matches('/');
        // (a place that begins with a stroke has an empty name first)
        let inside = !path.is_empty()
            && !path.contains(['\\', '\0'])
            && path.split('/').all(|name| !name.is_empty() && name != "..");
        if !inside {
            return fault(line, format!("{what} is a place inside the app's own folder, written from that folder; `{text}` is not"));
        }
        let names: Vec<&str> = path.split('/').filter(|name| *name != ".").collect();
        Ok(match names.is_empty() {
            true => ".".to_string(),
            false => names.join("/"),
        })
    }

    /// What the files at `source` say the part is written in.
    fn language(&self, name: &str, source: &str, line: Option<usize>) -> Result<Language, Fault> {
        if self.files.is_dir(source) {
            if self.files.is_file(&within(source, "Cargo.toml")) {
                return Ok(Language::Rust {
                    package: self.crate_name(source, line)?,
                });
            }
            let sources = self.files.cpp_files(source);
            if sources.is_empty() {
                return fault(line, format!("[{name}] is `{source}/`, which holds neither a Cargo.toml (a Rust crate) nor a .cpp file (C++)"));
            }
            return Ok(Language::Cpp { sources });
        }
        if !source.ends_with(".cpp") {
            return fault(line, format!("[{name}] names the file `{source}`: a part is a crate's folder, a folder of .cpp files, or one .cpp file"));
        }
        Ok(Language::Cpp {
            sources: vec![source.to_string()],
        })
    }

    fn crate_name(&self, source: &str, line: Option<usize>) -> Result<String, Fault> {
        let file = within(source, "Cargo.toml");
        let Some(text_of) = self.text_of else {
            return Ok(String::new());
        };
        let bytes = text_of(&file).unwrap_or_default();
        let text = core::str::from_utf8(&bytes).unwrap_or_default();
        let name = ImDocument::parse(text).ok().and_then(|doc| {
            doc.as_table()
                .get("package")?
                .as_table_like()?
                .get("name")?
                .as_str()
                .map(str::to_string)
        });
        match name {
            Some(name) => Ok(name),
            None => fault(line, format!("{file} names no crate (it has no [package] name): a part is one crate, not a workspace of several")),
        }
    }

    /// No file is built into two parts, and no crate is two parts. Each
    /// thing that is built: its table's name, its place, its language,
    /// its line.
    fn one_source_each(
        &self,
        built: &[(String, &str, &Language, Option<usize>)],
    ) -> Result<(), Fault> {
        for (at, (b, source, language, line)) in built.iter().enumerate() {
            for (a, earlier_source, earlier_language, _) in &built[..at] {
                match (earlier_language, language) {
                    (Language::Cpp { sources: one }, Language::Cpp { sources: other }) => {
                        if let Some(file) = one.iter().find(|file| other.contains(file)) {
                            return fault(*line, format!("[{b}] would build `{file}`, which [{a}] builds too. Name one .cpp file for each part, or give each a folder of its own"));
                        }
                    }
                    _ if earlier_source == source => {
                        return fault(
                            *line,
                            format!(
                                "[{b}] names `{source}`, which is [{a}] already: one crate is one part"
                            ),
                        );
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    // ---- libraries -------------------------------------------------------

    fn library(&self, name: &str, item: &Item, line: Option<usize>) -> Result<Table, Fault> {
        let Some(table) = item.as_table_like() else {
            return fault(line, format!("an outside library is a table: write [lib.{name}] on a line of its own, and its keys under it"));
        };
        let what = |key: &str| format!("[lib.{name}] {key}");
        let (mut handle, mut locations) = (None, None);
        let (mut include, mut include_as, mut sources, mut defines) = (None, None, None, None);
        for (key, value) in table.iter() {
            let line = self.line_of(table, key).or(line);
            match key {
                "handle" => {
                    let text = string(value, line, &what(key))?;
                    if !a_handle(&text) {
                        return fault(line, format!("[lib.{name}] handle is a handle of the file store, as `psibase files id` prints one: 59 characters that begin with bafkrei or bafybei; `{text}` is not one"));
                    }
                    handle = Some(text);
                }
                "locations" => locations = Some(strings(value, line, &what(key))?),
                "git" | "commit" | "sha256" => {
                    let why = match key {
                        "git" => "a library is named by the handle of its archive, and where the bytes are kept is a location",
                        "commit" => "the handle names the archive's bytes, whichever commit they are of",
                        _ => "the handle holds the archive to its bytes, as the hash did",
                    };
                    return fault(line, format!("[lib.{name}] has the key `{key}`, which is no longer one: {why}. {LIBRARY_INSTEAD}"));
                }
                "include" => include = Some(self.place(value, line, &what(key))?),
                "include-as" => include_as = Some(string(value, line, &what(key))?),
                "sources" => sources = Some(strings(value, line, &what(key))?),
                "defines" => defines = Some(strings(value, line, &what(key))?),
                other => return fault(line, format!("[lib.{name}] has no key `{other}`. A library's keys are: handle, locations, and where it departs from the usual layout include, include-as, sources, defines")),
            }
        }
        let Some(handle) = handle else {
            return fault(line, format!("[lib.{name}] has no `handle`. An outside library is named by the handle of its archive in the file store (handle = \"bafy...\"); where the archive's bytes are to be had is said beside it (locations)"));
        };
        Ok(Table {
            name: name.to_string(),
            line,
            origin: Origin::Outside {
                handle,
                locations: locations.unwrap_or_default(),
                include: include.unwrap_or_else(|| "include".to_string()),
                include_as,
                sources,
                defines: defines.unwrap_or_default(),
            },
        })
    }

    /// Holds every name a part uses to a folder of the project or to a
    /// table, and every table to a part that uses it.
    fn libraries(&self, tables: Vec<Table>) -> Result<Vec<Library>, Fault> {
        let mut libraries: Vec<Library> = Vec::new();
        for (user, line, names) in &self.used {
            let table_of_the_user = user.table();
            for name in names {
                let uses_it = |library: &mut Library| match user {
                    User::Part(role) => library.used_by.push(*role),
                    User::Module(module) => library.used_by_modules.push(module.clone()),
                };
                if let Some(library) = libraries.iter_mut().find(|l| &l.name == name) {
                    uses_it(library);
                    continue;
                }
                let one_name =
                    !name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != "..";
                if !one_name {
                    return fault(*line, format!("[{}] uses `{name}`: a library is named by one word, the name of its folder in {LIBRARIES}/ or of its table [lib.NAME]", table_of_the_user));
                }
                let folder = format!("{LIBRARIES}/{name}");
                let table = tables.iter().find(|t| &t.name == name);
                let origin = match (table, self.files.is_dir(&folder)) {
                    (Some(table), true) => return fault(table.line, format!("`{name}` is both a folder ({folder}/) and a table [lib.{name}]: a library is one or the other")),
                    (Some(table), false) => table.origin.clone(),
                    (None, true) => Origin::Project { folder },
                    (None, false) => return fault(*line, format!("[{}] uses `{name}`, and there is no folder `{folder}/` and no table [lib.{name}]. A library of your own goes in that folder; an outside one gets the table, with the handle of its archive", table_of_the_user)),
                };
                let mut library = Library {
                    name: name.clone(),
                    origin,
                    used_by: Vec::new(),
                    used_by_modules: Vec::new(),
                };
                uses_it(&mut library);
                libraries.push(library);
            }
        }
        if let Some(table) = tables
            .iter()
            .find(|t| libraries.iter().all(|l| l.name != t.name))
        {
            return fault(table.line, format!("no part uses [lib.{0}]: write \"{0}\" in a part's `uses`, or take the table out", table.name));
        }
        Ok(libraries)
    }

    // ---- pages -----------------------------------------------------------

    fn pages(&self, item: &Item, line: Option<usize>) -> Result<Pages, Fault> {
        let Some(table) = item.as_table_like() else {
            return fault(
                line,
                "`pages` is a table: write [pages] on a line of its own, and its keys under it",
            );
        };
        let (mut source, mut entry) = (None, None);
        let mut scripts = Vec::new();
        let mut single_page = false;
        let mut policy: Vec<(String, String)> = DEFAULT_POLICY
            .iter()
            .map(|(part, value)| (part.to_string(), value.to_string()))
            .collect();
        for (key, value) in table.iter() {
            let line = self.line_of(table, key).or(line);
            match key {
                "source" => source = Some((self.place(value, line, "[pages] source")?, line)),
                "entry" => entry = Some((self.place(value, line, "[pages] entry")?, line)),
                "build" => return fault(line, format!("[pages] has the key `build`, which is no longer one: no build runs a command of the pages' own. {PAGES_INSTEAD}")),
                "output" => return fault(line, format!("[pages] has the key `output`, which is no longer one: there is no command of the pages' own whose output it would be. {PAGES_INSTEAD}")),
                "single-page" => match value.as_bool() {
                    Some(yes) => single_page = yes,
                    None => return fault(line, "[pages] single-page is true or false, without quotes"),
                },
                "policy" => {
                    let Some(parts) = value.as_table_like() else {
                        return fault(line, "the policy is a table: write [pages.policy], and under it the parts that differ");
                    };
                    for (part, value) in parts.iter() {
                        let line = self.line_of(parts, part).or(line);
                        let text = string(value, line, &format!("[pages.policy] {part}"))?;
                        let a_name = !part.is_empty()
                            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
                        if !a_name {
                            return fault(line, format!("[pages.policy] `{part}` is not the name of a part of a policy: letters, digits and hyphens (connect-src)"));
                        }
                        if text.contains([';', '\n', '\r']) {
                            return fault(line, format!("[pages.policy] {part} holds a `;` or a line break: one line here is one part of the policy"));
                        }
                        if text.contains('\0') {
                            return fault(line, format!("[pages.policy] {part} holds a zero byte: a part of the policy is text"));
                        }
                        match policy.iter_mut().find(|(name, _)| name == part) {
                            Some((_, value)) => *value = text,
                            None => policy.push((part.to_string(), text)),
                        }
                    }
                }
                "scripts" => {
                    let Some(table) = value.as_table_like() else {
                        return fault(line, "[pages.scripts] is a table: under it a line for each script, the name it has in the site and the file it is bundled from (\"approve.js\" = \"ui/src/approve.ts\")");
                    };
                    for (name, value) in table.iter() {
                        let line = self.line_of(table, name).or(line);
                        let stem = name.strip_suffix(".js").or_else(|| name.strip_suffix(".mjs"));
                        let a_name = stem.is_some_and(|stem| !stem.is_empty() && !stem.starts_with('.'))
                            && !name.contains(['/', '\\', '\0']);
                        if !a_name {
                            return fault(line, format!("[pages.scripts] `{name}` is not a script's name: a file name of the site that ends in .js or .mjs, with no folder (\"approve.js\")"));
                        }
                        if name == ENTRY_SCRIPT {
                            return fault(line, format!("[pages.scripts] {name} is the name the build gives the entry's own script. Choose another"));
                        }
                        let file = self.place(value, line, &format!("[pages.scripts] {name}"))?;
                        if !self.files.is_file(&file) {
                            return fault(line, format!("[pages.scripts] {name} names `{file}`, which is not a file of the app"));
                        }
                        scripts.push(Script {
                            name: name.to_string(),
                            file,
                        });
                    }
                }
                other => return fault(line, format!("[pages] has no key `{other}`. Its keys are: entry, source, single-page, and the tables [pages.policy] and [pages.scripts]")),
            }
        }
        let entry = match entry {
            Some((file, line)) => {
                if !self.files.is_file(&file) {
                    return fault(line, format!("[pages] entry names `{file}`, which is not a file of the app: it is the file the pages are bundled from, by its path from the app's folder (entry = \"ui/src/main.ts\")"));
                }
                Some(file)
            }
            None => None,
        };
        let source = match source {
            Some((source, line)) => {
                if !self.files.is_dir(&source) {
                    return fault(line, format!("[pages] names `{source}`, which is not a folder of the app. The usual place is `site/`"));
                }
                Some(source)
            }
            None if entry.is_some() => None,
            None => {
                if !self.files.is_dir("site") {
                    return fault(line, "[pages] has no `source`, and its usual place `site/` does not exist. Make the folder, name another with source = \"...\", or take [pages] out");
                }
                Some("site".to_string())
            }
        };
        Ok(Pages {
            source,
            entry,
            scripts,
            single_page,
            policy: policy
                .iter()
                .map(|(part, value)| format!("{part} {value};"))
                .collect(),
        })
    }

    // ---- what the chain must hold ------------------------------------------

    fn dependencies(
        &self,
        item: &Item,
        line: Option<usize>,
    ) -> Result<Vec<(String, String, Option<usize>)>, Fault> {
        let Some(table) = item.as_table_like() else {
            return fault(line, "`dependencies` is a table: write [dependencies], and under it a line for each service: account = \"why\"");
        };
        let mut out = Vec::new();
        for (account, value) in table.iter() {
            let line = self.line_of(table, account).or(line);
            match value.as_str() {
                Some(reason) if !reason.trim().is_empty() => {
                    out.push((account.to_string(), reason.to_string(), line))
                }
                _ => return fault(line, format!("[dependencies] {account} says in words why the app needs it: {account} = \"why\"")),
            }
        }
        Ok(out)
    }

    // ---- the install steps -------------------------------------------------

    /// Each step as written: the service where it names one, the method,
    /// the arguments, and its line.
    fn install(&self, item: &Item, line: Option<usize>) -> Result<Vec<WrittenStep>, Fault> {
        let Some(tables) = item.as_array_of_tables() else {
            return fault(line, "an install step is a table of its own: write [[install]] on a line, once for each step, and its keys under it (method = \"init\")");
        };
        let mut out = Vec::new();
        for table in tables.iter() {
            let line = self.line(table.span()).or(line);
            if out.len() == MOST_STEPS {
                return fault(
                    line,
                    format!("an app has at most {MOST_STEPS} install steps, and this is one more"),
                );
            }
            let mut service = None;
            let mut method = None;
            let mut arguments = Vec::new();
            for (key, value) in table.iter() {
                let line = self.line_of(table, key).or(line);
                match key {
                    "method" => {
                        let name = step_text(value, line, "[[install]] method", "name the action the step sends")?;
                        // Mirror: `AppManifest::parse` refuses the same
                        // step (rust/psibase/src/app_folder.rs).
                        if name.starts_with('#') {
                            return fault(line, format!("[[install]] method {name:?} begins with `#`, which is how a method's number is written: a step names the action it sends by its name"));
                        }
                        method = Some(name);
                    }
                    "service" => service = Some(step_text(value, line, "[[install]] service", "name the account the step is sent to, or take the line out and it is the app's own")?),
                    "arguments" => {
                        let Some(members) = value.as_table_like() else {
                            return fault(line, "[[install]] arguments is a table of the action's arguments by name: arguments = { name = \"value\" }");
                        };
                        arguments = self.members(members, line, 0)?;
                    }
                    "sender" => return fault(line, "[[install]] has no key `sender`: an install step is sent by the app's account and by no other. Take the line out"),
                    other => return fault(line, format!("[[install]] has no key `{other}`. A step's keys are: method, service, arguments")),
                }
            }
            let Some(method) = method else {
                return fault(
                    line,
                    "[[install]] names the action it sends: method = \"init\"",
                );
            };
            out.push((service, method, arguments, line));
        }
        Ok(out)
    }

    /// The members of a table among a step's arguments, in the order
    /// written. `inside`: how many lists and tables the table is inside.
    fn members(
        &self,
        table: &dyn TableLike,
        line: Option<usize>,
        inside: usize,
    ) -> Result<Vec<(String, Argument)>, Fault> {
        let mut out = Vec::new();
        for (name, item) in table.iter() {
            let line = self.line_of(table, name).or(line);
            let argument = match item {
                Item::Value(value) => self.argument(name, value, line, inside)?,
                Item::Table(members) => {
                    may_nest(name, line, inside)?;
                    Argument::Table(self.members(members, line, inside + 1)?)
                }
                Item::ArrayOfTables(tables) => {
                    may_nest(name, line, inside + 1)?;
                    Argument::List(
                        tables
                            .iter()
                            .map(|members| {
                                Ok(Argument::Table(self.members(members, line, inside + 2)?))
                            })
                            .collect::<Result<_, Fault>>()?,
                    )
                }
                Item::None => continue,
            };
            out.push((name.to_string(), argument));
        }
        Ok(out)
    }

    fn argument(
        &self,
        name: &str,
        value: &Value,
        line: Option<usize>,
        inside: usize,
    ) -> Result<Argument, Fault> {
        let line = self.line(value.span()).or(line);
        Ok(match value {
            Value::String(text) => Argument::Text(text.value().clone()),
            Value::Integer(whole) if a_script_says(*whole.value()) => {
                Argument::Whole(*whole.value())
            }
            Value::Integer(_) => {
                return fault(line, format!("[[install]] arguments: `{name}` holds a whole number of 2^53 or more either side of nought, which a script that reads psibase.json cannot hold: write it as a text in quotes"));
            }
            Value::Boolean(yes) => Argument::Bool(*yes.value()),
            Value::Array(values) => {
                may_nest(name, line, inside)?;
                Argument::List(
                    values
                        .iter()
                        .map(|value| self.argument(name, value, line, inside + 1))
                        .collect::<Result<_, Fault>>()?,
                )
            }
            Value::InlineTable(members) => {
                may_nest(name, line, inside)?;
                Argument::Table(self.members(members, line, inside + 1)?)
            }
            Value::Float(_) => {
                return fault(line, format!("[[install]] arguments: `{name}` holds a number that is not written as a whole number, which a step does not say as such: write a whole number with no point and no exponent, and any other as a text in quotes"));
            }
            Value::Datetime(_) => {
                return fault(line, format!("[[install]] arguments: `{name}` holds a date or a time, which a step does not say as such: write it as a text in quotes"));
            }
        })
    }
}

/// A list or table of the argument `name` that is inside `inside` others
/// is refused where that is deeper than a step's arguments go.
fn may_nest(name: &str, line: Option<usize>, inside: usize) -> Result<(), Fault> {
    if inside >= MOST_NESTING {
        return fault(line, format!("[[install]] arguments: `{name}` holds lists and tables more than {MOST_NESTING} deep"));
    }
    Ok(())
}

/// What the build writes for every app, so that no app repeats it: the
/// service that passes requests to a query service, the one that keeps
/// the folder, the one that sets code.
fn by_build(app: &App) -> Vec<Dependency> {
    let mut out = Vec::new();
    let mut add = |account: &str, reason: &str| {
        out.push(Dependency {
            account: account.to_string(),
            reason: reason.to_string(),
            by_build: true,
        })
    };
    if app.units.iter().any(|unit| unit.role == Role::Query) {
        add(
            "http",
            "passes HTTP requests to the query service, and says who is asking",
        );
    }
    if app.pages.is_some() {
        add(
            "ipfs",
            "keeps the app's folder, and serves the site from it",
        );
    } else {
        add("ipfs", "keeps the app's folder");
    }
    if !app.code().is_empty() {
        add(
            "setcode",
            "sets the account's code when the folder is deployed",
        );
    }
    out
}

/// Whether `text` is a handle of the file store: the text of a content
/// id of version 1 with a sha2-256 digest, of a raw leaf or of a node.
/// It is `b`, then 58 characters of base32 in small letters, which are
/// 36 bytes: 1, the kind (0x55 or 0x70), 0x12, 0x20, and the digest.
///
/// This is the file store's own rule (`ipfs_core::Cid::parse`), which a
/// crate that reaches nothing of the machine does not link; a test of
/// the build (`rust/app-build/tests/handles.rs`) holds the two to say
/// the same of every text.
fn a_handle(text: &str) -> bool {
    let text = text.as_bytes();
    if text.len() != 59 || text[0] != b'b' {
        return false;
    }
    let mut bytes = [0u8; 36];
    let (mut held, mut bits, mut at) = (0u32, 0u32, 0usize);
    for letter in &text[1..] {
        let value = match letter {
            b'a'..=b'z' => letter - b'a',
            b'2'..=b'7' => letter - b'2' + 26,
            _ => return false,
        };
        held = (held << 5) | u32::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes[at] = (held >> bits) as u8;
            at += 1;
            held &= (1 << bits) - 1;
        }
    }
    // (58 characters carry 290 bits: the last two are zero)
    held == 0
        && at == 36
        && bytes[0] == 1
        && matches!(bytes[1], 0x55 | 0x70)
        && bytes[2] == 0x12
        && bytes[3] == 0x20
}

/// A stack's size as a table says it, in bytes.
fn bytes_of_a_stack(item: &Item, line: Option<usize>, table: &str) -> Result<u32, Fault> {
    match item.as_integer().and_then(|n| u32::try_from(n).ok()) {
        Some(bytes) if bytes > 0 => Ok(bytes),
        _ => fault(
            line,
            format!("[{table}] stack-size is a number of bytes: stack-size = 32768"),
        ),
    }
}

/// A step's `method` or `service`: a text that says something.
fn step_text(item: &Item, line: Option<usize>, what: &str, instead: &str) -> Result<String, Fault> {
    match item.as_str() {
        Some("") => fault(line, format!("{what} is empty: {instead}")),
        Some(text) => Ok(text.to_string()),
        None => fault(line, format!("{what} is a text in quotes")),
    }
}

fn string(item: &Item, line: Option<usize>, what: &str) -> Result<String, Fault> {
    match item.as_str() {
        Some(text) if !text.is_empty() => Ok(text.to_string()),
        _ => fault(line, format!("{what} is a text in quotes")),
    }
}

fn strings(item: &Item, line: Option<usize>, what: &str) -> Result<Vec<String>, Fault> {
    let list = item.as_array().and_then(|array| {
        array
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(str::to_string)
            })
            .collect::<Option<Vec<String>>>()
    });
    match list {
        Some(list) => Ok(list),
        None => fault(
            line,
            format!("{what} is a list of texts in quotes: [\"one\", \"two\"]"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::moves;
    use alloc::format;

    /// THE STEP AT THE MOST HOLDS EVERY CHARACTER THAT `moves` NAMES
    /// beyond the control characters, written as its number
    /// (`tests/step-at-the-most/psibase.json`). Another reader of a step
    /// that keeps a list of its own is held to that file: a character
    /// added to `moves` is added to the file, and the other reader's test
    /// of the file then says that its list lacks one.
    #[test]
    fn the_step_at_the_most_holds_every_character_that_moves_beyond_the_controls() {
        const WRITTEN: &str = include_str!("../tests/step-at-the-most/psibase.json");
        let mut named = 0;
        for c in ('\0'..=char::MAX).filter(|c| moves(*c) && !c.is_control()) {
            named += 1;
            assert!(
                WRITTEN.contains(&format!("\\u{:04x}", c as u32)),
                "U+{:04X} is not in the file",
                c as u32
            );
        }
        assert!(named > 0);
    }
}
