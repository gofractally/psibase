//! The reader as a module: what it is asked and what it answers, in
//! bytes.
//!
//! The toolkit builds in a browser and runs this crate as a WebAssembly
//! module with no imports (`module.sh`). A module is called with numbers
//! alone, so what it is asked and what it answers are bytes in its own
//! memory. The layout is the one the toolkit's adapter reads; [`plan`]
//! and [`cargo`] are what the module's two exports of those names answer
//! with, and are here for every target so that the layout is tested
//! where no module is built (`tests/wire.rs`).
//!
//! THE MODULE'S EXPORTS, five: `memory`; `input(n)`, which gives the
//! place for `n` bytes to ask with; `plan()` and `cargo()`, each of
//! which reads what was put there and gives the length of its answer;
//! `output()`, which gives the answer's place. A place holds until the
//! next call, and the memory may have grown by then.
//!
//! THE BYTES. Every number is little-endian. `u32`: four bytes. `text`:
//! a `u32` length, then that many bytes of UTF-8. `tag`: one byte, 0 or
//! 1. `option`: a tag, then a text where the tag is 1. `list`: a `u32`
//! count, then that many texts.
//!
//! `plan` IS ASKED with the bytes of `app.toml` as a text, then the name
//! of every file of the project, each a text, to the end. IT ANSWERS a
//! tag. 0, a fault: a `u32` line (0: the fault is of the whole file),
//! then the fault's words as it says itself (`app.toml line 2: ...`). 1,
//! the app:
//!
//! ```text
//! option  account
//! option  name
//! u32     parts, each:
//!           text    the table's name (service, index.2 ...)
//!           text    source
//!           tag     1: C++, then a list, its .cpp files. 0: Rust
//!           list    uses
//!           u32     stack-size (0: none)
//!           option  the project's own headers
//!           text    the file it becomes
//! tag     pages; where 1:
//!           option  source
//!           option  entry
//!           tag     single-page
//!           text    the policy
//! u32     libraries, each:
//!           text    name
//!           list    what it is compiled into: the tables' names
//!                   (query, module.hash ...)
//!           tag     0: the project's own, then a text, its folder.
//!                   1: an outside one, then: text handle, list
//!                   locations, text include, option include-as, tag
//!                   and (where 1) list sources, list defines
//! list    what is carried as it is
//! u32     dependencies, each: text account, text reason, tag (1: the
//!         build wrote it)
//! text    psibase.json
//! ```
//!
//! and ONLY WHERE THE APP HAS A MODULE OR A SCRIPT, after that:
//!
//! ```text
//! u32     modules, each:
//!           text    name
//!           text    the file it becomes (site/NAME.wasm)
//!           tag     1: built here, then: text source, tag (1: C++,
//!                   then a list, its .cpp files; 0: Rust), list uses,
//!                   u32 stack-size (0: none), option the project's
//!                   own headers.
//!                   0: not built here, then: text handle, list
//!                   locations
//! u32     scripts, each: text the name in the site, text the file it
//!         is bundled from
//! ```
//!
//! `cargo` IS ASKED with the bytes of a `Cargo.toml` as one text and
//! nothing after it. IT ANSWERS a tag. 0: a `u32` line and the words
//! (`Cargo.toml line 3: ...`). 1: the file's top table, as a value. A
//! value is one byte and what follows it: 0 a table (a `u32` count, then
//! a text key and a value each); 1 a list (a `u32` count, then the
//! values); 2 a text; 3 true or false (a tag); 4 a number (eight bytes,
//! a 64-bit float). A whole number of 2^53 or more, a date and a number
//! that is not finite are refused: a number of a script cannot say them.
//! This export says nothing of an app: it reads the file of a crate for
//! the toolkit, which compiles the crate.
//!
//! WHAT THE LAYOUT HAS NO PLACE FOR. It was not made here, and it is
//! kept as the toolkit's adapter reads it, so that the adapter reads
//! this module as it is. `plan` is given no text of any file, so the
//! module does not name a Rust part's crate ([`Language::Rust`] is a tag
//! and no more); it says neither the account a code file is set as
//! ([`App::set_as`]: it is the account and the entry of that file in
//! `psibase.json`'s `code`) nor the page a bundle is put into
//! ([`crate::Pages::shell`]); an app's install steps ([`App::install`])
//! are in the text of `psibase.json` and nowhere else; it has no number
//! of its own to tell one layout from the next; and what follows
//! `psibase.json` is there for some apps and not for others.

use crate::{manifest, read_names, App, Fault, Language, Made, Origin, Role};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use toml_edit::{ImDocument, Item, TableLike, Value};

/// What was asked with is not the texts it is to be.
const MALFORMED: &str = "malformed reader input";

/// What the module's `plan` answers when it is asked with `asked`.
pub fn plan(asked: &[u8]) -> Vec<u8> {
    let read = match given(asked) {
        Some((description, names)) => read_names(description, names),
        None => Err(Fault {
            line: None,
            text: MALFORMED.to_string(),
        }),
    };
    let mut reply = Reply(Vec::new());
    match read {
        Err(fault) => {
            reply.tag(false);
            reply.number(fault.line.unwrap_or(0));
            reply.text(&fault.to_string());
        }
        Ok(app) => {
            reply.tag(true);
            reply.app(&app);
        }
    }
    reply.0
}

/// The description and the names `plan` was asked with.
fn given(mut asked: &[u8]) -> Option<(&[u8], Vec<&str>)> {
    let description = taken(&mut asked)?;
    let mut names = Vec::new();
    while !asked.is_empty() {
        names.push(core::str::from_utf8(taken(&mut asked)?).ok()?);
    }
    Some((description, names))
}

/// The text at the front of `asked`, which is left holding the rest.
fn taken<'a>(asked: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length: [u8; 4] = asked.get(..4)?.try_into().ok()?;
    let rest = &asked[4..];
    let length = usize::try_from(u32::from_le_bytes(length)).ok()?;
    if length > rest.len() {
        return None;
    }
    let (bytes, rest) = rest.split_at(length);
    *asked = rest;
    Some(bytes)
}

/// An answer, as it is written.
struct Reply(Vec<u8>);

impl Reply {
    fn tag(&mut self, value: bool) {
        self.0.push(u8::from(value));
    }

    /// (No count and no line here reaches 2^32: what is asked with is
    /// shorter than that.)
    fn number(&mut self, n: usize) {
        self.0.extend_from_slice(&(n as u32).to_le_bytes());
    }

    fn text(&mut self, value: &str) {
        self.number(value.len());
        self.0.extend_from_slice(value.as_bytes());
    }

    fn option(&mut self, value: &Option<String>) {
        self.tag(value.is_some());
        if let Some(value) = value {
            self.text(value);
        }
    }

    fn list(&mut self, values: &[String]) {
        self.number(values.len());
        for value in values {
            self.text(value);
        }
    }

    /// What is built from source: a part's, or a module's.
    fn built(
        &mut self,
        source: &str,
        language: &Language,
        uses: &[String],
        stack_size: Option<u32>,
        own_headers: &Option<String>,
    ) {
        self.text(source);
        match language {
            Language::Rust { .. } => self.tag(false),
            Language::Cpp { sources } => {
                self.tag(true);
                self.list(sources);
            }
        }
        self.list(uses);
        self.number(stack_size.unwrap_or(0) as usize);
        self.option(own_headers);
    }

    fn app(&mut self, app: &App) {
        self.option(&app.account);
        self.option(&app.name);
        self.number(app.units.len());
        for unit in &app.units {
            self.text(&unit.role.table());
            self.built(
                &unit.source,
                &unit.language,
                &unit.uses,
                unit.stack_size,
                &unit.own_headers,
            );
            self.text(&app.file(unit.role));
        }
        self.tag(app.pages.is_some());
        if let Some(pages) = &app.pages {
            self.option(&pages.source);
            self.option(&pages.entry);
            self.tag(pages.single_page);
            self.text(&pages.policy);
        }
        self.number(app.libraries.len());
        for library in &app.libraries {
            self.text(&library.name);
            let mut users: Vec<String> = library.used_by.iter().map(Role::table).collect();
            users.extend(
                library
                    .used_by_modules
                    .iter()
                    .map(|module| format!("module.{module}")),
            );
            self.list(&users);
            match &library.origin {
                Origin::Project { folder } => {
                    self.tag(false);
                    self.text(folder);
                }
                Origin::Outside {
                    handle,
                    locations,
                    include,
                    include_as,
                    sources,
                    defines,
                } => {
                    self.tag(true);
                    self.text(handle);
                    self.list(locations);
                    self.text(include);
                    self.option(include_as);
                    self.tag(sources.is_some());
                    if let Some(sources) = sources {
                        self.list(sources);
                    }
                    self.list(defines);
                }
            }
        }
        self.list(&app.carried);
        self.number(app.dependencies.len());
        for dependency in &app.dependencies {
            self.text(&dependency.account);
            self.text(&dependency.reason);
            self.tag(dependency.by_build);
        }
        self.text(&manifest(app));

        // What the layout has no place for, only where there is any.
        let scripts = match &app.pages {
            Some(pages) => pages.scripts.as_slice(),
            None => &[],
        };
        if app.modules.is_empty() && scripts.is_empty() {
            return;
        }
        self.number(app.modules.len());
        for module in &app.modules {
            self.text(&module.name);
            self.text(&module.file());
            match &module.made {
                Made::Built {
                    source,
                    language,
                    uses,
                    stack_size,
                    own_headers,
                } => {
                    self.tag(true);
                    self.built(source, language, uses, *stack_size, own_headers);
                }
                Made::Carried { handle, locations } => {
                    self.tag(false);
                    self.text(handle);
                    self.list(locations);
                }
            }
        }
        self.number(scripts.len());
        for script in scripts {
            self.text(&script.name);
            self.text(&script.file);
        }
    }
}

/// What the module's `cargo` answers when it is asked with `asked`.
pub fn cargo(asked: &[u8]) -> Vec<u8> {
    let mut reply = Reply(Vec::new());
    reply.tag(true);
    if let Err((line, words)) = reply.cargo_file(asked) {
        reply.0.clear();
        reply.tag(false);
        reply.number(line);
        reply.text(&format!("Cargo.toml line {line}: {words}"));
    }
    reply.0
}

/// A value that cannot be answered.
type Unsaid<'a> = &'a Value;

impl Reply {
    /// The file `cargo` was asked with, as a value; or the line and the
    /// words of what is wrong.
    fn cargo_file(&mut self, asked: &[u8]) -> Result<(), (usize, String)> {
        let mut rest = asked;
        let data = match taken(&mut rest) {
            Some(data) if rest.is_empty() => data,
            _ => return Err((1, MALFORMED.to_string())),
        };
        let line = |at: usize| 1 + data[..at].iter().filter(|byte| **byte == b'\n').count();
        let text = core::str::from_utf8(data)
            .map_err(|not| (line(not.valid_up_to()), "expected UTF-8".to_string()))?;
        let document = ImDocument::parse(text).map_err(|not| {
            (
                line(not.span().map_or(0, |span| span.start)),
                not.message().to_string(),
            )
        })?;
        self.cargo_table(document.as_table()).map_err(|value| {
            (
                line(value.span().map_or(0, |span| span.start)),
                "unsupported Cargo metadata value".to_string(),
            )
        })
    }

    fn cargo_table<'a>(&mut self, table: &'a dyn TableLike) -> Result<(), Unsaid<'a>> {
        self.0.push(0);
        self.number(table.len());
        for (key, item) in table.iter() {
            self.text(key);
            match item {
                Item::Table(table) => self.cargo_table(table)?,
                Item::ArrayOfTables(tables) => {
                    self.0.push(1);
                    self.number(tables.len());
                    for table in tables.iter() {
                        self.cargo_table(table)?;
                    }
                }
                Item::Value(value) => self.cargo_value(value)?,
                Item::None => unreachable!("a table that was read holds no empty place"),
            }
        }
        Ok(())
    }

    fn cargo_value<'a>(&mut self, value: &'a Value) -> Result<(), Unsaid<'a>> {
        match value {
            Value::InlineTable(table) => self.cargo_table(table)?,
            Value::Array(values) => {
                self.0.push(1);
                self.number(values.len());
                for value in values.iter() {
                    self.cargo_value(value)?;
                }
            }
            Value::String(text) => {
                self.0.push(2);
                self.text(text.value());
            }
            Value::Boolean(yes) => {
                self.0.push(3);
                self.tag(*yes.value());
            }
            Value::Integer(n) if n.value().unsigned_abs() < 1 << 53 => {
                self.0.push(4);
                self.0.extend_from_slice(&(*n.value() as f64).to_le_bytes());
            }
            Value::Float(n) if n.value().is_finite() => {
                self.0.push(4);
                self.0.extend_from_slice(&n.value().to_le_bytes());
            }
            _ => return Err(value),
        }
        Ok(())
    }
}

/// The exports of the module. They are there in the module's build
/// alone (`module.sh`): a program that links this crate has none of
/// them.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod exports {
    use alloc::vec::Vec;
    use core::cell::UnsafeCell;

    /// The one place for what is asked with and for what is answered.
    struct Place(UnsafeCell<Vec<u8>>);

    // SAFETY: a module of this target has one thread, and a call of an
    // export ends before the next begins.
    unsafe impl Sync for Place {}

    static PLACE: Place = Place(UnsafeCell::new(Vec::new()));

    fn place() -> &'static mut Vec<u8> {
        // SAFETY: as above; no export keeps what it is given here past
        // its own end.
        unsafe { &mut *PLACE.0.get() }
    }

    /// The place for `n` bytes to ask with, all of them zero.
    #[no_mangle]
    pub extern "C" fn input(n: usize) -> *mut u8 {
        let bytes = place();
        bytes.clear();
        bytes.resize(n, 0);
        bytes.as_mut_ptr()
    }

    /// Where the last answer is.
    #[no_mangle]
    pub extern "C" fn output() -> *const u8 {
        place().as_ptr()
    }

    /// Answers [`super::plan`]; gives the answer's length.
    #[no_mangle]
    pub extern "C" fn plan() -> usize {
        let bytes = place();
        *bytes = super::plan(bytes);
        bytes.len()
    }

    /// Answers [`super::cargo`]; gives the answer's length.
    #[no_mangle]
    pub extern "C" fn cargo() -> usize {
        let bytes = place();
        *bytes = super::cargo(bytes);
        bytes.len()
    }
}
