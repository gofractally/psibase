//! An app as a folder of its account's files, and its deploy in one
//! transaction (gofractally/psibase#2482; `packages/user/Ipfs/APP.md`).
//!
//! The folder is laid out by where each wasm runs (here the folder of a
//! project named `forum`):
//!
//! ```text
//! psibase.json                the manifest ([`AppManifest`])
//! profile.json                the app's profile (not read here)
//! appstore/                   the store's listing (not read here)
//! server/forum.wasm           the account's service  + forum.schema.json
//! server/forum-query.wasm     its query service, +1  + forum-query.schema.json
//! server/forum-index1.wasm …  index services, +2 …   + forum-index1.schema.json
//! server/forum-validate.wasm  a validator, +255      + forum-validate.schema.json
//! server/nodelocal.wasm       runs on a node; never deployed
//! client/client-plugin.wasm[.br]
//! cli/cli.wasm[.br]           the terminal view
//! site/                       pages (and the site's settings, `_spa`, `_csp`)
//! ```
//!
//! A code file is named for the PROJECT it is built from, then its kind.
//! The project's name is the account's, unless the project says another
//! (a second implementation of one account's service does). The names are
//! for people: `psibase.json` alone says which file is the code of which
//! account ([`AppManifest::code`]).
//!
//! The CLIENT reads the manifest; the chain is told what it says as the
//! arguments of the Files action `deploy`, and parses no JSON.
//!
//! A deploy is one transaction ([`deploy_actions`]): for each code file
//! the account does not already run, the account's consent to exactly
//! that code (`setcode.authCode`), then `ipfs.deploy`, which reads the
//! files, calls `setCode` and makes the folder the account's `/site`.

use crate::files_format::Digest;
pub use crate::files_format::{APP_MANIFEST, APP_PAGES};
use crate::services::{ipfs, setcode};
use crate::{
    new_account_owned_action, preapprove_action, reg_server, AccountNumber, Action, ServiceWrapper,
    Subaccount,
};
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::collections::{BTreeMap, BTreeSet};

// Mirror: the four constants of these names in rust/app-reader/src/lib.rs,
// to which the reader of `app.toml` holds the `psibase.json` it writes.
// A test here holds each to the reader's source line.

/// The most install steps an app has.
pub const MOST_STEPS: usize = 16;
/// The most bytes one install step comes to as a build writes it in
/// `psibase.json`, from its opening brace to its closing one, however
/// the file at hand is spaced.
pub const MOST_STEP_BYTES: usize = 4096;
/// The most lists and tables, one inside another, among the arguments of
/// an install step.
pub const MOST_NESTING: usize = 8;
/// The most bytes a `psibase.json` is: what the App Store reads of one.
pub const MOST_MANIFEST_BYTES: usize = 16 * 1024;

/// Where an app folder's code is: by where it runs, on the chain.
pub const SERVER_FOLDER: &str = "server";
/// The sub-account a validator's code is set on: the last one, so that
/// the index services (`+2` …) never reach it.
pub const VALIDATOR_SUB: u8 = 255;
/// The node-local service: carried by the folder, installed by a node's
/// operator, never by a deploy.
pub const NODE_LOCAL_FILE: &str = "server/nodelocal.wasm";
/// The files of the pages folder that are the site's settings (SITES.md).
pub const SPA_FILE: &str = "_spa";
pub const CSP_FILE: &str = "_csp";

/// How a code file is named, as the words of a refusal say it.
const NAMED: &str = "server/<project>.wasm, server/<project>-query.wasm, server/<project>-index<N>.wasm, server/<project>-validate.wasm";

/// THE RULE OF `server/`: a code file is a `.wasm` file directly in
/// `server/`, and the account it is the code of is said by `psibase.json`
/// alone ([`AppManifest::code`]), never by the file's name.
///
/// The name of the code file at `path` (`forum-query` of
/// `server/forum-query.wasm`). None: the path is not a code file's place.
fn code_name(path: &str) -> Option<&str> {
    let name = path.strip_prefix("server/")?.strip_suffix(".wasm")?;
    (!name.is_empty() && !name.contains('/')).then_some(name)
}

/// A kind alone is no name: `service`, `query`, `validate`, `index<N>`.
/// A file so named does not say which project it was built from, and two
/// projects of one account would both write it.
fn kind_alone(name: &str) -> bool {
    matches!(name, "service" | "query" | "validate")
        || name
            .strip_prefix("index")
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The sub-account a value of `code` says: `""` is the app's account (0),
/// `"+N"` its sub-account N, from 1 to 255 and written plainly (`"+1"`,
/// not `"+01"`). None: the value is no account of the app.
fn sub_of(target: &str) -> Option<u8> {
    if target.is_empty() {
        return Some(0);
    }
    let number = target.strip_prefix('+')?;
    if number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse::<u8>().ok()
}

/// The schema of a wasm is the file beside it: `server/forum.wasm` has
/// `server/forum.schema.json`. (A `.br` after `.wasm` is left out.)
pub fn schema_file(wasm: &str) -> String {
    let stem = wasm.strip_suffix(".br").unwrap_or(wasm);
    format!("{}.schema.json", stem.strip_suffix(".wasm").unwrap_or(stem))
}

/// A service an app was built against. Checked by clients before a
/// deploy; a mismatch is a warning, not a failure. (Nothing checks it
/// yet.)
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppDependency {
    /// Why the app needs it, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The schema of that service the app was built against: the sha-256,
    /// in hex, of the bytes of that service's schema file (the one beside
    /// its service's code file, in ITS folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
}

/// What the site's settings are. The settings THEMSELVES are files of the
/// pages folder (`site/_spa`, `site/_csp`: they are served from there and
/// switch with it); what is said here must be what those files say, and
/// is checked where the folder is read.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSite {
    /// Single-page mode: the pages folder holds a file `_spa`.
    #[serde(rename = "single-page", default)]
    pub single_page: bool,
    /// The site's Content-Security-Policy: the text of the pages folder's
    /// file `_csp`. None: it has none, and the default policy applies.
    #[serde(
        rename = "content-policy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub content_policy: Option<String>,
}

/// An install step: an action the app's account sends each time the app
/// is installed, after its code is set. It is written so that doing it
/// again changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppInstallStep {
    /// The account the action is sent to.
    pub service: String,
    /// The action's method, by its name.
    pub method: String,
    /// The action's arguments by name: each a text, a whole number under
    /// 2^53 either side of nought, true or false, or a list or a table of
    /// those.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub arguments: serde_json::Map<String, serde_json::Value>,
}

/// `psibase.json`: what an app folder is. (The app's name and what is
/// said of it to people are in `profile.json` and `appstore/`.)
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppManifest {
    /// The account the app was built for. A service reads and writes its
    /// tables under the name compiled into it, so its code runs only as
    /// that account: a deploy by another account is refused where this is
    /// read. Left out (an app of pages only): any account may deploy it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The code files, by their path in the folder, and the account each
    /// is the code of: `""` the app's account, `"+1"` its query service,
    /// `"+2"` and up its index services, `"+255"` a validator. THIS MAP
    /// ALONE says whose code a file is; the file's name does not. It is
    /// the folder's own statement of what a deploy sets, checked against
    /// the folder ([`AppManifest::check_folder`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub code: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<AppSite>,
    /// The services the app was built against, by account.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, AppDependency>,
    /// The install steps, in the order they are done. A deploy does not
    /// run them yet ([`AppManifest::install_note`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub install: Vec<AppInstallStep>,
}

/// A value of `psibase.json` as it is written. The typed reading alone
/// does not show it: a map keeps the last of two members with one name,
/// a list is read as members in their order, and a number too far from
/// nought is rounded.
enum Written {
    Null,
    TextOrBool,
    Whole(u64),
    OtherNumber(f64),
    List(Vec<Written>),
    Table(Vec<(String, Written)>),
    Deeper,
}

/// Safety: lists and tables inside this many others are passed over
/// unread ([`Written::Deeper`]), so the stack a file takes to read is
/// bounded whatever it holds. A `psibase.json` goes less deep.
const READ_DEEP: usize = 32;
const _: () = assert!(READ_DEEP > 3 + MOST_NESTING);

struct Inside(usize);

impl<'de> serde::Deserialize<'de> for Written {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Written, D::Error> {
        Inside(0).deserialize(from)
    }
}

impl<'de> DeserializeSeed<'de> for Inside {
    type Value = Written;

    fn deserialize<D: serde::Deserializer<'de>>(self, from: D) -> Result<Written, D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Inside {
    type Value = Written;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Written, E> {
        Ok(Written::Null)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Written, E> {
        Ok(Written::TextOrBool)
    }

    fn visit_str<E>(self, _: &str) -> Result<Written, E> {
        Ok(Written::TextOrBool)
    }

    fn visit_u64<E>(self, whole: u64) -> Result<Written, E> {
        Ok(Written::Whole(whole))
    }

    fn visit_i64<E>(self, whole: i64) -> Result<Written, E> {
        Ok(Written::Whole(whole.unsigned_abs()))
    }

    fn visit_f64<E>(self, number: f64) -> Result<Written, E> {
        Ok(Written::OtherNumber(number))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Written, A::Error> {
        if self.0 == READ_DEEP {
            while list.next_element::<IgnoredAny>()?.is_some() {}
            return Ok(Written::Deeper);
        }
        let mut entries = Vec::new();
        while let Some(entry) = list.next_element_seed(Inside(self.0 + 1))? {
            entries.push(entry);
        }
        Ok(Written::List(entries))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut table: A) -> Result<Written, A::Error> {
        if self.0 == READ_DEEP {
            while table.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            return Ok(Written::Deeper);
        }
        let mut members = Vec::new();
        while let Some(name) = table.next_key::<String>()? {
            members.push((name, table.next_value_seed(Inside(self.0 + 1))?));
        }
        Ok(Written::Table(members))
    }
}

impl Written {
    fn members(&self, place: &str) -> Result<&[(String, Written)], anyhow::Error> {
        match self {
            Written::Table(members) => Ok(members),
            Written::List(_) => Err(anyhow::anyhow!(
                "{APP_MANIFEST}: {place} is written as a list ([...]), not as members by name ({{...}})"
            )),
            _ => Ok(&[]),
        }
    }

    fn held(&self) -> Result<(), anyhow::Error> {
        let top = self.members("the file")?;
        written_once(top, "")?;
        for (name, value) in top {
            match (name.as_str(), value) {
                ("code", Written::Table(files)) => written_once(files, "code: ")?,
                ("site", _) => written_once(value.members("site")?, "site: ")?,
                ("dependencies", Written::Table(services)) => {
                    written_once(services, "dependencies: ")?;
                    for (account, dependency) in services {
                        let place = format!("dependencies: {account:?}");
                        written_once(dependency.members(&place)?, &format!("{place}: "))?;
                    }
                }
                ("install", Written::List(steps)) => {
                    for (before, step) in steps.iter().enumerate() {
                        let place = format!("install: step {}", before + 1);
                        let said = step.members(&place)?;
                        written_once(said, &format!("{place}: "))?;
                        if let Some((_, arguments)) =
                            said.iter().find(|(name, _)| name == "arguments")
                        {
                            let place = format!("{place}: arguments");
                            let arguments = arguments.members(&place)?;
                            written_once(arguments, &format!("{place}: "))?;
                            for (name, argument) in arguments {
                                let place = format!("{place}: {name:?}");
                                argument.said_by_a_step(0, &place, &place)?;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Mirror: `argument` and `may_nest` of rust/app-reader/src/lib.rs,
    /// which say what a build writes among a step's arguments.
    fn said_by_a_step(
        &self,
        inside: usize,
        argument: &str,
        place: &str,
    ) -> Result<(), anyhow::Error> {
        let holds = |what: &str| Err(anyhow::anyhow!("{APP_MANIFEST}: {place} holds {what}"));
        let deeper = || {
            Err(anyhow::anyhow!(
                "{APP_MANIFEST}: {argument} holds lists and tables more than {MOST_NESTING} deep"
            ))
        };
        match self {
            Written::TextOrBool => Ok(()),
            Written::Whole(whole) if *whole < 1 << 53 => Ok(()),
            Written::OtherNumber(number) if number.abs() < (1u64 << 53) as f64 => holds("a number written with a fraction, with an exponent or as -0, which a step does not say as such: write a whole number in digits alone, and any other number as a text in quotes"),
            Written::Whole(_) | Written::OtherNumber(_) => holds("a whole number of 2^53 or more either side of nought, which a script that reads psibase.json cannot hold: write it as a text in quotes"),
            Written::Null => holds("null, which a step does not say: an argument is a text, a whole number, true or false, or a list or a table of those"),
            Written::Deeper => deeper(),
            Written::List(_) | Written::Table(_) if inside >= MOST_NESTING => deeper(),
            Written::List(entries) => entries.iter().enumerate().try_for_each(|(before, entry)| {
                let place = format!("{place}: entry {}", before + 1);
                entry.said_by_a_step(inside + 1, argument, &place)
            }),
            Written::Table(members) => {
                written_once(members, &format!("{place}: "))?;
                members.iter().try_for_each(|(name, member)| {
                    let place = format!("{place}: {name:?}");
                    member.said_by_a_step(inside + 1, argument, &place)
                })
            }
        }
    }
}

fn written_once(members: &[(String, Written)], place: &str) -> Result<(), anyhow::Error> {
    let mut names = BTreeSet::new();
    for (name, _) in members {
        if !names.insert(name) {
            return Err(anyhow::anyhow!(
                "{APP_MANIFEST}: {place}{name:?} is written twice"
            ));
        }
    }
    Ok(())
}

/// How many levels in a step stands in `psibase.json`: the file, its
/// `install`.
const STEP_LEVEL: usize = 2;

/// Mirror: `step_bytes`, `said`, `write` and `quoted` of
/// rust/app-reader/src/manifest.rs. The reader measures a step by this
/// text, so the two write a step alike, byte for byte.
fn step_as_built(step: &AppInstallStep) -> String {
    let level = "    ".repeat(STEP_LEVEL + 1);
    let mut out = format!("{{\n{level}\"service\": ");
    write_text(&step.service, &mut out);
    out.push_str(&format!(",\n{level}\"method\": "));
    write_text(&step.method, &mut out);
    if !step.arguments.is_empty() {
        out.push_str(&format!(",\n{level}\"arguments\": "));
        write_members(&step.arguments, STEP_LEVEL + 1, &mut out);
    }
    out.push_str(&format!("\n{}}}", "    ".repeat(STEP_LEVEL)));
    out
}

fn write_value(value: &serde_json::Value, depth: usize, out: &mut String) {
    use serde_json::Value;
    match value {
        Value::String(text) => write_text(text, out),
        Value::Bool(yes) => out.push_str(if *yes { "true" } else { "false" }),
        Value::Number(_) | Value::Null => out.push_str(&value.to_string()),
        Value::Array(values) if values.is_empty() => out.push_str("[]"),
        Value::Array(values) => {
            out.push_str("[\n");
            for (at, value) in values.iter().enumerate() {
                out.push_str(&"    ".repeat(depth + 1));
                write_value(value, depth + 1, out);
                out.push_str(if at + 1 < values.len() { ",\n" } else { "\n" });
            }
            out.push_str(&"    ".repeat(depth));
            out.push(']');
        }
        Value::Object(members) => write_members(members, depth, out),
    }
}

fn write_members(
    members: &serde_json::Map<String, serde_json::Value>,
    depth: usize,
    out: &mut String,
) {
    if members.is_empty() {
        return out.push_str("{}");
    }
    out.push_str("{\n");
    for (at, (name, member)) in members.iter().enumerate() {
        out.push_str(&"    ".repeat(depth + 1));
        write_text(name, out);
        out.push_str(": ");
        write_value(member, depth + 1, out);
        out.push_str(if at + 1 < members.len() { ",\n" } else { "\n" });
    }
    out.push_str(&"    ".repeat(depth));
    out.push('}');
}

/// Mirror: `quoted` of rust/app-reader/src/manifest.rs, by which a build
/// writes a text, and a member's name, in `psibase.json`
/// (packages/user/Ipfs/APP.md, "`psibase.json`, byte for byte"). In a
/// text a quote and a backslash have a backslash before them; a line
/// break, a carriage return and a tab are `\n`, `\r` and `\t`; every
/// other control character (U+0000 to U+001F, so U+0008 and U+000C too,
/// and U+007F to U+009F), the separators U+2028 and U+2029, and a
/// character that turns the reading order (U+061C, U+200E, U+200F,
/// U+202A to U+202E, U+2066 to U+2069) are `\u` and four hex digits in
/// lower case; every other character is written as it is, one beyond
/// U+FFFF too. A stock JSON writer writes other bytes (`\b` and `\f`,
/// and U+007F and up as they are), so a step is not measured by one.
fn write_text(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if moves(c) => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Mirror: `moves` of rust/app-reader/src/lib.rs: the characters that a
/// build writes as their numbers.
fn moves(c: char) -> bool {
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

impl AppManifest {
    /// Reads and checks a `psibase.json`.
    ///
    /// A file can be written by hand, so it is held to what a build
    /// writes. It is at most [`MOST_MANIFEST_BYTES`] bytes. No member is
    /// written twice, anywhere in it. The file, `site`, a dependency and
    /// an install step are each written as members by name, never as a
    /// list. There are at most [`MOST_STEPS`] install steps, each at most
    /// [`MOST_STEP_BYTES`] bytes as a build writes it. A step's `method`
    /// is a method's name, not the `#` spelling of its number. A step
    /// sent to the app's own account, or to a sub-account of it, is sent
    /// to an account that `code` names a file for. An argument of a step
    /// is a text, a whole number under 2^53 either side of nought, true
    /// or false, or a list or a table of those, at most [`MOST_NESTING`]
    /// one inside another.
    pub fn parse(text: &str) -> Result<AppManifest, anyhow::Error> {
        if text.len() > MOST_MANIFEST_BYTES {
            return Err(anyhow::anyhow!(
                "{APP_MANIFEST}: it is {} bytes, and a {APP_MANIFEST} is at most {MOST_MANIFEST_BYTES}",
                text.len()
            ));
        }
        serde_json::from_str::<Written>(text)
            .map_err(|e| anyhow::anyhow!("{APP_MANIFEST}: {e}"))?
            .held()?;
        let manifest: AppManifest =
            serde_json::from_str(text).map_err(|e| anyhow::anyhow!("{APP_MANIFEST}: {e}"))?;
        let mut app = None;
        if let Some(account) = &manifest.account {
            let name = account.parse::<crate::AccountName>().map_err(|_| {
                anyhow::anyhow!("{APP_MANIFEST}: account: {account:?} is not an account name")
            })?;
            if name.number().is_subaccount() {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: account: the app's account is a primary account, not {account}"));
            }
            app = Some(name.number());
        }
        // (the file that is said to be each account's code, so far)
        let mut said: BTreeMap<u8, &String> = BTreeMap::new();
        for (path, target) in &manifest.code {
            if path.ends_with(".wasm.br") {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {path} is compressed code, which cannot be deployed yet (gofractally/psibase#2480): the folder must hold the module as compiled, {}",
                    path.trim_end_matches(".br")
                ));
            }
            if path == NODE_LOCAL_FILE {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: code: {path} runs on a node, not on the chain: a node's operator installs it, and a deploy never does. Take it out of \"code\""));
            }
            let Some(name) = code_name(path) else {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {path:?} is not a code file's place: a code file is a .wasm file directly in server/, named for its project ({NAMED})"
                ));
            };
            if kind_alone(name) {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {path} is named for its kind alone. A code file is named for its project, then its kind: {NAMED}. Which account each is the code of is said by its value here (\"\", \"+1\", ...), not by its name"
                ));
            }
            let Some(sub) = sub_of(target) else {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {path} is said to be the code of {target:?}, which is no account of the app: \"\" is the app's own account, \"+N\" its sub-account N (1 to 255, written plainly: \"+1\")"
                ));
            };
            if let Some(other) = said.insert(sub, path) {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {other} and {path} are both said to be the code of {target:?}: an account runs one"
                ));
            }
        }
        if manifest.account.is_none() && !manifest.code.is_empty() {
            return Err(anyhow::anyhow!("{APP_MANIFEST}: an app with code says which account it was built for (\"account\")"));
        }
        for (account, dependency) in &manifest.dependencies {
            account.parse::<crate::AccountName>().map_err(|_| {
                anyhow::anyhow!("{APP_MANIFEST}: dependencies: {account:?} is not an account name")
            })?;
            if dependency
                .schema
                .as_ref()
                .is_some_and(|schema| crate::files_format::digest_of_hex(schema).is_none())
            {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: dependencies: the schema of {account} is a sha-256 in hex"
                ));
            }
        }
        if manifest.account.is_none() && !manifest.install.is_empty() {
            return Err(anyhow::anyhow!("{APP_MANIFEST}: an app with install steps says which account sends them (\"account\")"));
        }
        if manifest.install.len() > MOST_STEPS {
            return Err(anyhow::anyhow!(
                "{APP_MANIFEST}: install: step {} is one more than an app has: at most {MOST_STEPS} install steps",
                MOST_STEPS + 1
            ));
        }
        for (before, step) in manifest.install.iter().enumerate() {
            let at = before + 1;
            let bytes = step_as_built(step).len();
            if bytes > MOST_STEP_BYTES {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: install: step {at} comes to {bytes} bytes as a build writes it, and a step is at most {MOST_STEP_BYTES}"));
            }
            let AppInstallStep {
                service, method, ..
            } = step;
            let to = service.parse::<crate::AccountName>().map_err(|_| {
                anyhow::anyhow!("{APP_MANIFEST}: install: step {at} is sent to {service:?}, which is not an account name")
            })?;
            if method.is_empty()
                || method.starts_with('#')
                || method.parse::<crate::MethodNumber>().is_err()
            {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: install: step {at} sends {method:?}, which is not a method's name"));
            }
            // Mirror: the reader of app.toml refuses the same step
            // (rust/app-reader/src/lib.rs, where it reads the steps).
            let (primary, sub) = to.number().split();
            if Some(primary) == app && !said.contains_key(&sub.0) {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: install: step {at} is sent to {service}, an account of this app, and \"code\" names no file as that account's code"));
            }
        }
        Ok(manifest)
    }

    /// What a deploy says of the install steps, where the app has any.
    pub fn install_note(&self) -> Option<String> {
        match self.install.len() {
            0 => None,
            1 => Some(format!(
                "1 install step is listed in {APP_MANIFEST}; a deploy does not run it yet"
            )),
            steps => Some(format!(
                "{steps} install steps are listed in {APP_MANIFEST}; a deploy does not run them yet"
            )),
        }
    }

    /// What a deploy says of the dependencies, where the app lists any.
    pub fn dependencies_note(&self) -> Option<String> {
        match self.dependencies.len() {
            0 => None,
            1 => Some(format!(
                "1 dependency is listed in {APP_MANIFEST}; nothing checks it yet"
            )),
            listed => Some(format!(
                "{listed} dependencies are listed in {APP_MANIFEST}; nothing checks them yet"
            )),
        }
    }

    /// The code files: the sub-account number (0: the account itself; 1:
    /// its query service; 2 and up: its index services; 255: a validator)
    /// and the file's path in the folder, in the order of the numbers.
    /// The number is the one the map's VALUE says.
    pub fn code_files(&self) -> Vec<(u8, String)> {
        let mut out: Vec<(u8, String)> = self
            .code
            .iter()
            .filter_map(|(path, target)| Some((sub_of(target)?, path.clone())))
            .collect();
        out.sort();
        out
    }

    /// The app is deployed by the account it was built for.
    pub fn check_account(&self, account: AccountNumber) -> Result<(), anyhow::Error> {
        if let Some(built_for) = &self.account {
            if built_for.parse::<crate::AccountName>()?.number() != account {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST} says this app was built for the account {built_for}, not {account}: a service's code runs only as the account whose name is compiled into it"
                ));
            }
        }
        Ok(())
    }

    /// Holds what `psibase.json` says to the folder it is in (`files`:
    /// path within the folder, as `/site/index.html`, and bytes) and to
    /// the account that deploys it. The fault, in words.
    pub fn check_folder(
        &self,
        account: AccountNumber,
        files: &[(String, Vec<u8>)],
    ) -> Result<(), anyhow::Error> {
        self.check_account(account)?;
        let file = |path: &str| {
            files
                .iter()
                .find(|(name, _)| name.strip_prefix('/') == Some(path))
                .map(|(_, bytes)| bytes)
        };
        for (_, path) in self.code_files() {
            match file(&path) {
                None => return Err(anyhow::anyhow!("{APP_MANIFEST} names the code file {path}, and the folder has none")),
                Some(bytes) if !bytes.starts_with(b"\0asm") => return Err(anyhow::anyhow!("the code file {path} is not a WebAssembly module as compiled (it does not begin with \\0asm)")),
                Some(_) => {}
            }
            let schema = schema_file(&path);
            if file(&schema).is_none() {
                return Err(anyhow::anyhow!("the code file {path} has no schema beside it: the folder must hold {schema}, extracted from that wasm when it was built"));
            }
        }
        // What is under server/, could be code, and is not said. (The
        // node-local service is nobody's code: it is carried.)
        for (name, _) in files {
            let Some(path) = name.strip_prefix('/') else {
                continue;
            };
            if !path.starts_with("server/") {
                continue;
            }
            if path.ends_with(".wasm.br") {
                return Err(anyhow::anyhow!(
                    "{path} is compressed code, which cannot be deployed yet (gofractally/psibase#2480): the folder must hold the module as compiled, {}",
                    path.trim_end_matches(".br")
                ));
            }
            if path.ends_with(".wasm") && path != NODE_LOCAL_FILE && !self.code.contains_key(path) {
                return Err(anyhow::anyhow!("the folder holds the code file {path}, and {APP_MANIFEST} does not name it in \"code\""));
            }
        }
        let spa = file(&format!("{APP_PAGES}/{SPA_FILE}")).is_some();
        let csp = file(&format!("{APP_PAGES}/{CSP_FILE}"))
            .map(|bytes| String::from_utf8_lossy(bytes).trim().to_string());
        let said = self.site.clone().unwrap_or_default();
        if spa != said.single_page {
            return Err(anyhow::anyhow!(
                "{APP_MANIFEST} says single-page is {}, and the folder has {} file {APP_PAGES}/{SPA_FILE}: the file is the setting (SITES.md)",
                said.single_page,
                if spa { "a" } else { "no" }
            ));
        }
        if csp.as_deref() != said.content_policy.as_deref().map(str::trim) {
            return Err(anyhow::anyhow!(
                "{APP_MANIFEST}'s content-policy is not the text of the folder's file {APP_PAGES}/{CSP_FILE} ({}): the file is the setting (SITES.md)",
                if csp.is_some() { "they differ" } else { "there is no such file" }
            ));
        }
        Ok(())
    }
}

/// The account a code file is for.
pub fn code_account(account: AccountNumber, sub: u8) -> AccountNumber {
    if sub == 0 {
        account
    } else {
        account.with_subaccount(Subaccount(sub))
    }
}

/// One code file of a deploy: what the folder holds, and what runs now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeState {
    pub sub: u8,
    pub name: String,
    /// The hash `setCode` records for the file: of the stream the file
    /// store makes of it ([`crate::app_deploy::deployed_code_hash`]).
    pub hash: Digest,
    /// The hash of the code the account runs; None: it has none.
    pub runs: Option<Digest>,
}

impl CodeState {
    pub fn changed(&self) -> bool {
        self.runs != Some(self.hash)
    }
}

/// THE ONE TRANSACTION of a deploy, sent by the app's account: the folder
/// at `folder` of its files becomes its app.
///
/// For each code file the account does not run already: `authCode`, the
/// account's consent to that code for itself or its sub-account, under VM
/// type 0 and the chain's default execution version (as `ipfs.deploy`
/// sets it). Where
/// the sub-account has no code yet, it is made first (owned by the
/// account, by `accounts.preapproveAcc` and `auth-delegate.newAccount`;
/// nothing if it exists), and the query service (`+1`) is
/// registered as the account's server. Then `ipfs.deploy`. Code that did
/// not change gets no action at all, and the chain skips it too.
pub fn deploy_actions(
    account: AccountNumber,
    folder: &str,
    manifest: &AppManifest,
    code: &[CodeState],
) -> Vec<Action> {
    let mut actions = Vec::new();
    for file in code.iter().filter(|file| file.changed()) {
        let target = code_account(account, file.sub);
        if file.sub != 0 && file.runs.is_none() {
            // (auth-delegate makes the account, so `accounts` is told first
            // that its primary wants it: as a package install does.)
            actions.extend(preapprove_action(account, target));
            actions.push(new_account_owned_action(account, target, account));
            if file.sub == 1 {
                actions.push(reg_server(account, target));
            }
        }
        // (VM type 0 and the chain's default version: what `ipfs.deploy` sets the code under.)
        actions.push(setcode::Wrapper::pack_from(account).authCode(target, file.hash.into(), 0, 0));
    }
    let files = manifest
        .code_files()
        .into_iter()
        .map(|(sub, name)| ipfs::CodeFile { sub, name })
        .collect();
    // (The folder itself becomes the account's `/site`.)
    actions.push(ipfs::Wrapper::pack_from(account).deploy(folder.to_string(), files, true));
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate as psibase;
    use crate::{account, MethodNumber};

    const FULL: &str = r#"{
        "account": "forum",
        "code": { "server/forum.wasm": "", "server/forum-query.wasm": "+1", "server/forum-index1.wasm": "+2", "server/forum-index2.wasm": "+3", "server/forum-validate.wasm": "+255" },
        "site": { "single-page": true, "content-policy": "default-src 'self';frame-ancestors 'self' home.{{root}};" },
        "dependencies": { "tokens": { "reason": "it moves tokens" }, "ipfs": {} }
    }"#;

    #[test]
    fn a_manifest_can_name_a_hashed_service() {
        let app = AppManifest::parse(r#"{"account":"abcdefghijklmnopqrstuvwx"}"#).unwrap();
        let id = account!("abcdefghijklmnopqrstuvwx");
        assert!(id.is_hashed());
        app.check_account(id).unwrap();
        assert!(app.check_account(account!("another")).is_err());
        assert!(AppManifest::parse(r##"{"account":"#ozfpdizuzqoya"}"##).is_err());
    }

    fn files_of(text: &str) -> Vec<(u8, String)> {
        AppManifest::parse(text).unwrap().code_files()
    }

    #[test]
    fn the_manifest_alone_says_which_account_a_file_under_server_is_the_code_of() {
        let manifest = AppManifest::parse(FULL).unwrap();
        assert_eq!(
            manifest.code_files(),
            vec![
                (0, "server/forum.wasm".to_string()),
                (1, "server/forum-query.wasm".to_string()),
                (2, "server/forum-index1.wasm".to_string()),
                (3, "server/forum-index2.wasm".to_string()),
                (255, "server/forum-validate.wasm".to_string())
            ]
        );
        // THE NAME SAYS NOTHING: the account is the one the value says,
        // also where the name ends as another kind's does.
        assert_eq!(
            files_of(r#"{"account":"a","code":{"server/a-query.wasm":"","server/a.wasm":"+1"}}"#),
            vec![
                (0, "server/a-query.wasm".to_string()),
                (1, "server/a.wasm".to_string())
            ]
        );
        // A second project of one account has a name of its own.
        assert_eq!(
            files_of(r#"{"account":"auth-any","code":{"server/auth-any-cpp.wasm":""}}"#),
            vec![(0, "server/auth-any-cpp.wasm".to_string())]
        );
        // Every sub-account can be said, and the files come in the order of the accounts.
        assert_eq!(
            files_of(
                r#"{"account":"a","code":{"server/a-b.wasm":"+254","server/a-c.wasm":"+10","server/a-d.wasm":"+9"}}"#
            ),
            vec![
                (9, "server/a-d.wasm".to_string()),
                (10, "server/a-c.wasm".to_string()),
                (254, "server/a-b.wasm".to_string())
            ]
        );
        assert_eq!(schema_file("server/forum.wasm"), "server/forum.schema.json");
        assert_eq!(
            schema_file("server/forum-query.wasm"),
            "server/forum-query.schema.json"
        );
        assert_eq!(
            schema_file("client/client-plugin.wasm.br"),
            "client/client-plugin.schema.json"
        );
        assert_eq!(code_account(account!("forum"), 1).to_string(), "forum+1");
        assert_eq!(
            code_account(account!("forum"), 255).to_string(),
            "forum+255"
        );
        // Pages only: nothing need be said.
        assert_eq!(AppManifest::parse("{}").unwrap().code_files(), vec![]);
        // Written again, it reads as it was.
        assert_eq!(
            AppManifest::parse(&serde_json::to_string(&manifest).unwrap()).unwrap(),
            manifest
        );
    }

    #[test]
    fn a_manifest_that_is_not_one_is_refused_in_words() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        assert!(fault("{").starts_with("psibase.json: "));
        assert!(
            fault(r#"{"acount":"a"}"#).contains("unknown field"),
            "a mistyped member is not passed over"
        );
        assert!(
            fault(r#"{"name":"A"}"#).contains("unknown field"),
            "the name is in profile.json"
        );
        let compressed = fault(r#"{"account":"a","code":{"server/a.wasm.br":""}}"#);
        assert!(
            compressed
                .contains("server/a.wasm.br is compressed code, which cannot be deployed yet")
                && compressed.contains("as compiled, server/a.wasm"),
            "{compressed}"
        );
        // A code file is a .wasm file directly in server/.
        for not_a_place in [
            "a.wasm",
            "server/a.js",
            "server/.wasm",
            "server/sub/a.wasm",
            "client/client-plugin.wasm",
        ] {
            let said = fault(&format!(
                r#"{{"account":"a","code":{{"{not_a_place}":""}}}}"#
            ));
            assert!(
                said.contains("is not a code file's place") && said.contains("directly in server/"),
                "{not_a_place}: {said}"
            );
        }
        assert!(
            fault(r#"{"account":"a","code":{"server/nodelocal.wasm":"+9"}}"#)
                .contains("a node's operator installs it")
        );
        assert!(
            fault(r#"{"code":{"server/a.wasm":""}}"#).contains("which account it was built for")
        );
        assert!(fault(r#"{"account":"a+1"}"#).contains("a primary account"));
        assert_eq!(
            fault(r#"{"account":"To Do"}"#),
            "psibase.json: account: \"To Do\" is not an account name"
        );
        assert_eq!(
            fault(r#"{"dependencies":{"http--server":{}}}"#),
            "psibase.json: dependencies: \"http--server\" is not an account name"
        );
        assert!(
            fault(r#"{"dependencies":{"tokens":"it moves tokens"}}"#).starts_with("psibase.json: ")
        );
        assert!(fault(r#"{"dependencies":{"tokens":{"schema":"xyz"}}}"#).contains("sha-256 in hex"));
    }

    // Mirror: byte for byte, a text that the reader of app.toml is held
    // to writing by its own test (rust/app-reader/tests/install.rs,
    // `the_manifest_says_the_steps_last_and_in_order`). The test
    // `the_copy_of_what_a_build_writes_is_what_the_readers_test_expects`
    // holds this copy to that file: when it goes red, copy the reader's
    // new expected text here.
    const WITH_STEPS: &str = r#"{
    "account": "chat",
    "code": {
        "server/chat.wasm": ""
    },
    "dependencies": {
        "ipfs": {
            "reason": "keeps the app's folder"
        },
        "setcode": {
            "reason": "sets the account's code when the folder is deployed"
        }
    },
    "install": [
        {
            "service": "chat",
            "method": "init"
        },
        {
            "service": "rooms+1",
            "method": "say",
            "arguments": {
                "words": [
                    "a \"b\"",
                    "c"
                ],
                "times": 2,
                "loud": false,
                "to": {
                    "room": "everyone"
                },
                "none": []
            }
        }
    ]
}
"#;

    const READERS_TEST: &str = include_str!("../../app-reader/tests/install.rs");

    #[test]
    fn the_copy_of_what_a_build_writes_is_what_the_readers_test_expects() {
        assert!(
            READERS_TEST.contains(&format!("r#\"{WITH_STEPS}\"#")),
            "WITH_STEPS is not, byte for byte, a whole text that rust/app-reader/tests/install.rs expects the reader of app.toml to write (the_manifest_says_the_steps_last_and_in_order). Copy the reader's expected text into WITH_STEPS, and hold the tests that read WITH_STEPS to the new text"
        );
    }

    const READER: &str = include_str!("../../app-reader/src/lib.rs");

    /// The number that the source of the reader of app.toml says for one
    /// of its mosts.
    fn most_said_by(source: &str, name: &str) -> usize {
        let begins = format!("pub const {name}: usize = ");
        let said = source
            .lines()
            .find_map(|line| line.strip_prefix(&begins))
            .and_then(|rest| rest.strip_suffix(';'))
            .unwrap_or_else(|| panic!("rust/app-reader/src/lib.rs has no line `{begins}<number>;`. AppManifest::parse holds psibase.json to the reader's {name}, and this test reads it from that line: if the reader renamed it or changed its type, read it here as the reader now says it"));
        said.split('*')
            .map(|factor| {
                factor.trim().replace('_', "").parse::<usize>().unwrap_or_else(|_| panic!("rust/app-reader/src/lib.rs says {name} is `{said}`, which this test cannot read: it reads a whole number or a product of whole numbers (16 * 1024). Make this test read what the reader now says"))
            })
            .product()
    }

    #[test]
    fn the_mosts_are_those_of_the_reader_of_app_toml() {
        for (name, most) in [
            ("MOST_STEPS", MOST_STEPS),
            ("MOST_STEP_BYTES", MOST_STEP_BYTES),
            ("MOST_NESTING", MOST_NESTING),
            ("MOST_MANIFEST_BYTES", MOST_MANIFEST_BYTES),
        ] {
            assert_eq!(
                most,
                most_said_by(READER, name),
                "{name} of rust/psibase/src/app_folder.rs is not the reader's (rust/app-reader/src/lib.rs): a psibase.json written by hand is held to what a build writes. Set the one here to the reader's"
            );
        }
    }

    #[test]
    fn a_most_of_the_reader_is_read_as_a_product_of_whole_numbers() {
        let said = |number: &str| {
            most_said_by(
                &format!("/// The most.\npub const MOST: usize = {number};\n"),
                "MOST",
            )
        };
        assert_eq!(said("16"), 16);
        assert_eq!(said("16 * 1024"), 16_384);
        assert_eq!(said("16_384"), 16_384);
    }

    #[test]
    #[should_panic(expected = "has no line `pub const MOST_STEPS: usize = <number>;`")]
    fn a_most_the_reader_no_longer_says_so_is_told_loudly() {
        most_said_by("pub const MOST_STEPS: u32 = 16;\n", "MOST_STEPS");
    }

    #[test]
    #[should_panic(expected = "says MOST_STEPS is `LIMIT + 1`, which this test cannot read")]
    fn a_most_that_cannot_be_read_is_told_loudly() {
        most_said_by("pub const MOST_STEPS: usize = LIMIT + 1;\n", "MOST_STEPS");
    }

    fn refused(text: &str) -> String {
        AppManifest::parse(text).unwrap_err().to_string()
    }

    /// Holds each text to the refusal it is to get, and names every text
    /// that gets another or none, not the first alone.
    fn each_is_refused(cases: &[(String, String)]) {
        let wrong: Vec<String> = cases
            .iter()
            .filter_map(|(text, said)| {
                let told = match AppManifest::parse(text) {
                    Ok(_) => "(nothing: it is taken)".to_string(),
                    Err(fault) => fault.to_string(),
                };
                (told != *said).then(|| format!("{text}\n    is told: {told}\n    and not: {said}"))
            })
            .collect();
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    /// The manifest of `chat`, an app with a service, and these install
    /// steps.
    fn with_steps(steps: &str) -> String {
        format!(r#"{{"account":"chat","code":{{"server/chat.wasm":""}},"install":[{steps}]}}"#)
    }

    /// That manifest with one step, which sends `init` to `chat` with
    /// these arguments.
    fn with_arguments(arguments: &str) -> String {
        with_steps(&format!(
            r#"{{"service":"chat","method":"init","arguments":{arguments}}}"#
        ))
    }

    #[test]
    fn install_steps_are_read_in_order_as_the_build_writes_them() {
        let manifest = AppManifest::parse(WITH_STEPS).unwrap();
        let steps: Vec<(&str, &str, String)> = manifest
            .install
            .iter()
            .map(|step| {
                (
                    step.service.as_str(),
                    step.method.as_str(),
                    serde_json::to_string(&step.arguments).unwrap(),
                )
            })
            .collect();
        assert_eq!(
            steps,
            [
                ("chat", "init", "{}".to_string()),
                (
                    "rooms+1",
                    "say",
                    r#"{"words":["a \"b\"","c"],"times":2,"loud":false,"to":{"room":"everyone"},"none":[]}"#
                        .to_string()
                ),
            ]
        );
        // Each step is measured by the text the build wrote for it.
        for step in &manifest.install {
            let built = step_as_built(step);
            assert_eq!(
                WITH_STEPS.matches(&format!("        {built}")).count(),
                1,
                "{built}"
            );
        }
        assert_eq!(
            manifest.install_note().as_deref(),
            Some("2 install steps are listed in psibase.json; a deploy does not run them yet")
        );
        // Written again, it reads as it was.
        assert_eq!(
            AppManifest::parse(&serde_json::to_string(&manifest).unwrap()).unwrap(),
            manifest
        );
        // An app with no step says nothing of them.
        let none = AppManifest::parse(FULL).unwrap();
        assert_eq!(none.install_note(), None);
        assert!(!serde_json::to_string(&none).unwrap().contains("install"));
    }

    #[test]
    fn a_deploys_notes_say_one_as_one_and_more_as_many() {
        let one = AppManifest::parse(&with_steps(r#"{"service":"chat","method":"init"}"#)).unwrap();
        assert_eq!(
            one.install_note().as_deref(),
            Some("1 install step is listed in psibase.json; a deploy does not run it yet")
        );
        let dependencies = |listed: &str| {
            AppManifest::parse(&format!(r#"{{"dependencies":{{{listed}}}}}"#))
                .unwrap()
                .dependencies_note()
        };
        assert_eq!(dependencies(""), None);
        assert_eq!(
            dependencies(r#""tokens":{}"#).as_deref(),
            Some("1 dependency is listed in psibase.json; nothing checks it yet")
        );
        assert_eq!(
            dependencies(r#""tokens":{},"ipfs":{}"#).as_deref(),
            Some("2 dependencies are listed in psibase.json; nothing checks them yet")
        );
    }

    #[test]
    fn an_install_step_that_is_not_one_is_refused_in_words() {
        assert_eq!(
            refused(&with_steps(
                r#"{"service":"chat","method":"init"},{"service":"To Do","method":"init"}"#
            )),
            "psibase.json: install: step 2 is sent to \"To Do\", which is not an account name"
        );
        assert_eq!(
            refused(&with_steps(r##"{"service":"#ozfpdizuzqoya","method":"init"}"##)),
            "psibase.json: install: step 1 is sent to \"#ozfpdizuzqoya\", which is not an account name"
        );
        // (no sub-account is written so: the reader of app.toml refuses a
        // step to these as well, in words of its own)
        for service in ["chat+", "chat+04"] {
            assert_eq!(
                refused(&with_steps(&format!(
                    r#"{{"service":"{service}","method":"init"}}"#
                ))),
                format!("psibase.json: install: step 1 is sent to {service:?}, which is not an account name")
            );
        }
        // (the last is the `#` spelling of a method's number, which names
        // a method everywhere else)
        for method in ["", "bad name", "init()", "#kujdx34aymc3w"] {
            assert_eq!(
                refused(&with_steps(&format!(
                    r#"{{"service":"chat","method":"{method}"}}"#
                ))),
                format!(
                    "psibase.json: install: step 1 sends {method:?}, which is not a method's name"
                )
            );
        }
        // The name that number is of is a method's name, long as it is.
        let long = "someVeryLongMethodNameThatHashes";
        assert_eq!(method(long).to_string(), "#kujdx34aymc3w");
        assert_eq!(
            AppManifest::parse(&with_steps(&format!(
                r#"{{"service":"chat","method":"{long}"}}"#
            )))
            .unwrap()
            .install[0]
                .method,
            long
        );
        assert!(
            refused(&with_steps(
                r#"{"service":"chat","method":"init","sender":"alice"}"#
            ))
            .contains("unknown field `sender`"),
            "no step names its sender"
        );
        assert!(refused(&with_steps(r#"{"service":"chat"}"#)).contains("missing field `method`"));
        assert!(refused(&with_steps(r#"{"method":"init"}"#)).contains("missing field `service`"));
        assert_eq!(
            refused(&with_steps(
                r#"{"service":"chat","method":"init","arguments":["everyone"]}"#
            )),
            "psibase.json: install: step 1: arguments is written as a list ([...]), not as members by name ({...})"
        );
        assert_eq!(
            refused(r#"{"account":"chat","install":{"method":"init"}}"#),
            "psibase.json: invalid type: map, expected a sequence at line 1 column 28"
        );
        assert_eq!(
            refused(r#"{"install":[{"service":"chat","method":"init"}]}"#),
            "psibase.json: an app with install steps says which account sends them (\"account\")"
        );
    }

    #[test]
    fn a_step_to_an_account_of_the_app_is_sent_to_code_the_app_has() {
        let sent = |code: &str, service: &str| {
            AppManifest::parse(&format!(
                r#"{{"account":"chat","code":{{{code}}},"install":[{{"service":"tokens","method":"open"}},{{"service":"{service}","method":"init"}}]}}"#
            ))
            .map(|manifest| manifest.install[1].service.clone())
            .map_err(|fault| fault.to_string())
        };
        let no_code = |service: &str| {
            Err(format!("psibase.json: install: step 2 is sent to {service}, an account of this app, and \"code\" names no file as that account's code"))
        };
        let query = r#""server/chat-query.wasm":"+1""#;
        assert_eq!(sent("", "chat"), no_code("chat"));
        assert_eq!(sent(query, "chat"), no_code("chat"));
        assert_eq!(sent(query, "chat+2"), no_code("chat+2"));
        assert_eq!(sent(query, "chat+1"), Ok("chat+1".to_string()));
        assert_eq!(
            sent(r#""server/chat.wasm":"""#, "chat"),
            Ok("chat".to_string())
        );
        let index_and_validator =
            r#""server/chat-index3.wasm":"+4","server/chat-validate.wasm":"+255""#;
        for has in ["chat+4", "chat+255"] {
            assert_eq!(sent(index_and_validator, has), Ok(has.to_string()));
        }
        for has_not in ["chat", "chat+1", "chat+3", "chat+254"] {
            assert_eq!(sent(index_and_validator, has_not), no_code(has_not));
        }
        // A step to another app's account is that app's to answer.
        for other in ["chatter", "chat-rooms", "tokens", "rooms+1"] {
            assert_eq!(sent("", other), Ok(other.to_string()));
        }
    }

    #[test]
    fn a_manifest_is_at_most_so_many_bytes() {
        let spaced = |bytes: usize| format!("{{}}{}", " ".repeat(bytes - 2));
        AppManifest::parse(&spaced(MOST_MANIFEST_BYTES)).unwrap();
        let said = "psibase.json: it is 16385 bytes, and a psibase.json is at most 16384";
        assert_eq!(refused(&spaced(MOST_MANIFEST_BYTES + 1)), said);
        // It is told so before it is read, whatever it holds.
        assert_eq!(refused(&"[".repeat(MOST_MANIFEST_BYTES + 1)), said);
    }

    #[test]
    fn an_app_has_at_most_so_many_steps() {
        let steps = |count: usize| {
            with_steps(&vec![r#"{"service":"chat","method":"init"}"#; count].join(","))
        };
        assert_eq!(
            AppManifest::parse(&steps(MOST_STEPS))
                .unwrap()
                .install
                .len(),
            MOST_STEPS
        );
        assert_eq!(
            refused(&steps(MOST_STEPS + 1)),
            "psibase.json: install: step 17 is one more than an app has: at most 16 install steps"
        );
    }

    /// The step that sends `init` to `chat` with one argument, `memo`, as
    /// a build writes it: in the layout of rust/app-reader/src/manifest.rs.
    fn built_with_memo(memo: &str) -> String {
        format!("{{\n            \"service\": \"chat\",\n            \"method\": \"init\",\n            \"arguments\": {{\n                \"memo\": \"{memo}\"\n            }}\n        }}")
    }

    #[test]
    fn a_step_is_at_most_so_many_bytes_as_a_build_writes_it() {
        let room = MOST_STEP_BYTES - built_with_memo("").len();
        let written = |memo: &str| with_arguments(&format!(r#"{{"memo":"{memo}"}}"#));
        let built =
            |memo: &str| step_as_built(&AppManifest::parse(&written(memo)).unwrap().install[0]);
        let too_long = |bytes: usize| {
            format!("psibase.json: install: step 1 comes to {bytes} bytes as a build writes it, and a step is at most 4096")
        };

        let fits = "m".repeat(room);
        assert_eq!(built(&fits), built_with_memo(&fits));
        assert_eq!(built(&fits).len(), MOST_STEP_BYTES);
        assert_eq!(refused(&written(&format!("{fits}m"))), too_long(4097));

        // Bytes, not characters: each of these is two.
        let wide = "\u{e9}".repeat(room / 2) + &"m".repeat(room % 2);
        assert_eq!(built(&wide).len(), MOST_STEP_BYTES);
        assert_eq!(refused(&written(&format!("{wide}\u{e9}"))), too_long(4098));

        // As a build writes it: a build writes this character, one byte in
        // the file at hand, as the six of its number.
        let numbered = "\u{7f}".repeat(room / 6) + &"m".repeat(room % 6);
        assert_eq!(
            built(&numbered),
            built_with_memo(&("\\u007f".repeat(room / 6) + &"m".repeat(room % 6)))
        );
        assert_eq!(built(&numbered).len(), MOST_STEP_BYTES);
        assert_eq!(refused(&written(&format!("{numbered}m"))), too_long(4097));

        // However the file at hand is spaced: a step that fits is taken
        // from a file that gives it more room than a build does, and a
        // step that is too long is refused in a file that packs it close.
        let spaced =
            format!(r#"{{"service":"chat","method":"init","arguments":{{"memo":"{fits}"}}}}"#)
                .replace(':', &format!(":{}", " ".repeat(200)));
        assert!(spaced.len() > MOST_STEP_BYTES);
        assert_eq!(
            step_as_built(&AppManifest::parse(&with_steps(&spaced)).unwrap().install[0]).len(),
            MOST_STEP_BYTES
        );
        let rows = 200;
        let packed = format!(
            r#"{{"service":"chat","method":"init","arguments":{{"rows":[{}]}}}}"#,
            vec!["1"; rows].join(",")
        );
        assert!(packed.len() < MOST_STEP_BYTES / 4);
        let built_rows = format!("{{\n            \"service\": \"chat\",\n            \"method\": \"init\",\n            \"arguments\": {{\n                \"rows\": [\n{}\n                ]\n            }}\n        }}", vec!["                    1"; rows].join(",\n"));
        assert!(built_rows.len() > MOST_STEP_BYTES);
        assert_eq!(refused(&with_steps(&packed)), too_long(built_rows.len()));

        // The service's and the method's texts count as the arguments do.
        let long = "a".repeat(MOST_STEP_BYTES);
        for (service, method) in [(long.as_str(), "init"), ("chat", long.as_str())] {
            let built = format!("{{\n            \"service\": \"{service}\",\n            \"method\": \"{method}\"\n        }}");
            assert_eq!(
                refused(&with_steps(&format!(
                    r#"{{"service":"{service}","method":"{method}"}}"#
                ))),
                too_long(built.len())
            );
        }
    }

    // Mirror: a file of the reader of app.toml, which the reader's own
    // test holds it to writing, byte for byte
    // (rust/app-reader/tests/install.rs,
    // `a_step_at_the_most_is_written_as_the_file_beside_it`): one step of
    // exactly MOST_STEP_BYTES bytes, its arguments MOST_NESTING deep by
    // lists alone and by tables and lists in turn, its first text with
    // one of each kind of character that a build writes in a way of its
    // own. The test below holds parse to the same file, so the reader and
    // parse cannot come to measure a step differently unseen. When it
    // goes red, find which of the two changed its measure.
    const AT_THE_MOST: &str = include_str!("../../app-reader/tests/step-at-the-most/psibase.json");

    #[test]
    fn the_readers_step_at_the_most_is_at_the_most_for_a_deploy() {
        let manifest = AppManifest::parse(AT_THE_MOST).unwrap();
        assert_eq!(manifest.install.len(), 1);

        // Its bytes. What parse writes of the step, to count it, is what
        // the reader wrote, from the opening brace to the closing one.
        let step = AT_THE_MOST
            .split_once("    \"install\": [\n        ")
            .and_then(|(_, steps)| steps.strip_suffix("\n    ]\n}\n"))
            .expect("the reader's file ends with its one step");
        let built = step_as_built(&manifest.install[0]);
        assert_eq!(built, step);
        assert_eq!(built.len(), MOST_STEP_BYTES);
        // One more byte is one too many.
        let fill = "\"fill\": \"m";
        assert_eq!(AT_THE_MOST.matches(fill).count(), 1);
        let longer = AT_THE_MOST.replacen(fill, "\"fill\": \"mm", 1);
        assert_eq!(longer.len(), AT_THE_MOST.len() + 1);
        assert_eq!(
            refused(&longer),
            "psibase.json: install: step 1 comes to 4097 bytes as a build writes it, and a step is at most 4096"
        );

        // Its depth. The file is taken as it is, and with one more list
        // inside either argument that goes deep it is refused: so each is
        // MOST_NESTING deep as parse counts. (200 bytes are taken out of
        // `fill` first, so that the step with one more list is not too
        // long as well.)
        let spare = format!("{fill}{}", "m".repeat(200));
        assert_eq!(AT_THE_MOST.matches(&spare).count(), 1);
        let shorter = AT_THE_MOST.replacen(&spare, fill, 1);
        assert_eq!(shorter.len(), AT_THE_MOST.len() - 200);
        AppManifest::parse(&shorter).unwrap();
        for (innermost, argument) in [("\"x\"", "deep"), ("\"eight\"", "both")] {
            assert_eq!(shorter.matches(innermost).count(), 1);
            let deeper = shorter.replacen(innermost, &format!("[{innermost}]"), 1);
            assert_eq!(deeper.len(), shorter.len() + 2);
            assert_eq!(
                refused(&deeper),
                format!("psibase.json: install: step 1: arguments: {argument:?} holds lists and tables more than 8 deep")
            );
        }
    }

    #[test]
    fn a_step_is_measured_with_each_character_as_a_build_writes_it() {
        // What the reader's file (AT_THE_MOST) does not hold: such a
        // character in a member's NAME; a line break and a carriage
        // return; and the three next to the ones the reader names
        // (U+202F, U+2065, U+206A), which are written as they are. The
        // file holds each of the fourteen in a text; the count below is
        // made by hand and stands without it.
        let name = "k\u{200f}";
        let text = "\u{61c}\u{200e}\u{200f}\u{2029}\u{202a}\u{202b}\u{202c}\u{202d}\u{202f}\u{2065}\u{2066}\u{2067}\u{2068}\u{2069}\u{206a}\n\r";
        // The step as a build writes it, set down by hand in the layout of
        // rust/app-reader/src/manifest.rs, a line of it to a line here.
        let built = |fill: &str| {
            format!(
                concat!(
                    "{{\n",
                    "            \"service\": \"tokens\",\n",
                    "            \"method\": \"init\",\n",
                    "            \"arguments\": {{\n",
                    "                \"k\\u200f\": \"\\u061c\\u200e\\u200f\\u2029\\u202a\\u202b\\u202c\\u202d\u{202f}\u{2065}\\u2066\\u2067\\u2068\\u2069\u{206a}\\n\\r\",\n",
                    "                \"fill\": \"{fill}\"\n",
                    "            }}\n",
                    "        }}"
                ),
                fill = fill
            )
        };
        // Its bytes beside the `m`s of `fill`, counted by hand:
        //   `{` and the line's end                            1 + 1 =   2
        //   12 spaces, `"service": "tokens",`, the end   12 + 20 + 1 =  33
        //   12 spaces, `"method": "init",`, the end      12 + 17 + 1 =  30
        //   12 spaces, `"arguments": {`, the end         12 + 14 + 1 =  27
        //   16 spaces, the name, `: `, the text, `,`, the end
        //                                 16 + 9 + 2 + 87 + 1 + 1 = 116
        //     the name: 2 quotes, `k`, `\u200f`            2 + 1 + 6 =   9
        //     the text: 2 quotes; 12 characters as their numbers, 6
        //     bytes each; U+202F, U+2065 and U+206A as they are, 3 bytes
        //     each; `\n` and `\r`, 2 bytes each       2 + 72 + 9 + 4 =  87
        //   16 spaces, `"fill": ""`, the end             16 + 10 + 1 =  27
        //   12 spaces, `}`, the end                       12 + 1 + 1 =  14
        //   8 spaces, `}`                                      8 + 1 =   9
        //                      2 + 33 + 30 + 27 + 116 + 27 + 14 + 9 = 258
        const BESIDE_THE_FILL: usize = 258;
        assert_eq!(built("").len(), BESIDE_THE_FILL);
        let fits = "m".repeat(MOST_STEP_BYTES - BESIDE_THE_FILL);

        // The file at hand has each of the characters as it is, as a
        // stock JSON writer leaves it.
        let at_hand = |fill: &str| {
            with_steps(&format!(
                r#"{{"service":"tokens","method":"init","arguments":{{"{name}":"{}","fill":"{fill}"}}}}"#,
                text.replace('\n', "\\n").replace('\r', "\\r")
            ))
        };
        let read = AppManifest::parse(&at_hand(&fits)).unwrap();
        assert_eq!(read.install[0].arguments[name], text);
        assert_eq!(step_as_built(&read.install[0]), built(&fits));
        // What a build wrote is read back as the same step.
        assert_eq!(
            AppManifest::parse(&with_steps(&built(&fits))).unwrap(),
            read
        );
        // One more byte is one too many, however the file spells the step.
        let too_long = "psibase.json: install: step 1 comes to 4097 bytes as a build writes it, and a step is at most 4096";
        let longer = format!("{fits}m");
        assert_eq!(refused(&at_hand(&longer)), too_long);
        assert_eq!(refused(&with_steps(&built(&longer))), too_long);
    }

    /// Lists and tables as deep as a step's arguments go, with an empty
    /// one of each, as a build writes the step.
    const DEEPEST: &str = r#"{
            "service": "chat",
            "method": "init",
            "arguments": {
                "a": [
                    {
                        "b": [
                            {
                                "c": [
                                    {
                                        "d": [
                                            {
                                                "e": 1,
                                                "f": "g \\ h",
                                                "i": true
                                            },
                                            [],
                                            {}
                                        ]
                                    }
                                ]
                            }
                        ]
                    }
                ],
                "j": -9007199254740991
            }
        }"#;

    #[test]
    fn lists_and_tables_are_at_most_so_many_deep_among_a_steps_arguments() {
        let deepest = with_steps(DEEPEST);
        let manifest = AppManifest::parse(&deepest).unwrap();
        assert_eq!(step_as_built(&manifest.install[0]), DEEPEST);

        let said =
            "psibase.json: install: step 1: arguments: \"rows\" holds lists and tables more than 8 deep";
        let within = |deep: usize, open: &str, innermost: &str, close: &str| {
            with_arguments(&format!(
                r#"{{"rows":{}{innermost}{}}}"#,
                open.repeat(deep),
                close.repeat(deep)
            ))
        };
        for (open, close) in [("[", "]"), (r#"{"in":"#, "}")] {
            AppManifest::parse(&within(MOST_NESTING, open, "1", close)).unwrap();
            assert_eq!(refused(&within(MOST_NESTING + 1, open, "1", close)), said);
            // An empty list or table is one.
            for empty in ["[]", "{}"] {
                AppManifest::parse(&within(MOST_NESTING - 1, open, empty, close)).unwrap();
                assert_eq!(refused(&within(MOST_NESTING, open, empty, close)), said);
            }
        }
        // Deeper than a file is read into, and deeper than the JSON
        // reader goes at all.
        for deep in [READ_DEEP, 2 * READ_DEEP, 2000] {
            assert_eq!(refused(&within(deep, "[", "1", "]")), said, "{deep}");
            assert_eq!(
                refused(&within(deep, r#"{"in":"#, "1", "}")),
                said,
                "{deep}"
            );
        }
    }

    #[test]
    fn an_argument_is_what_a_build_writes_for_one() {
        let with = |value: &str| with_arguments(&format!(r#"{{"share":{value}}}"#));
        for value in [
            "9007199254740991",
            "-9007199254740991",
            "0",
            "true",
            "false",
            r#""0.5""#,
            "[]",
            "{}",
            r#"[1,"two",[true],{"three":3}]"#,
        ] {
            let manifest =
                AppManifest::parse(&with(value)).unwrap_or_else(|fault| panic!("{fault}"));
            assert_eq!(
                serde_json::to_string(&manifest.install[0].arguments).unwrap(),
                format!(r#"{{"share":{value}}}"#)
            );
        }
        let holds = |place: &str, what: &str| {
            format!("psibase.json: install: step 1: arguments: {place} holds {what}")
        };
        let not_whole = "a number written with a fraction, with an exponent or as -0, which a step does not say as such: write a whole number in digits alone, and any other number as a text in quotes";
        let too_far = "a whole number of 2^53 or more either side of nought, which a script that reads psibase.json cannot hold: write it as a text in quotes";
        let null = "null, which a step does not say: an argument is a text, a whole number, true or false, or a list or a table of those";
        let mut cases = Vec::new();
        for value in ["0.5", "1.0", "1e3", "-1E0", "-0", "-0.0"] {
            cases.push((with(value), holds("\"share\"", not_whole)));
        }
        for value in [
            "9007199254740992",
            "-9007199254740992",
            "18446744073709551615",
            "18446744073709551617",
            "-9223372036854775809",
            "1e300",
        ] {
            cases.push((with(value), holds("\"share\"", too_far)));
        }
        cases.push((with("null"), holds("\"share\"", null)));
        // Wherever it is among the arguments, and said by its place.
        cases.push((
            with(r#"{"of":{"each":null}}"#),
            holds("\"share\": \"of\": \"each\"", null),
        ));
        cases.push((
            with("[1,[2,0.5]]"),
            holds("\"share\": entry 2: entry 2", not_whole),
        ));
        cases.push((
            with_steps(
                r#"{"service":"chat","method":"init"},{"service":"chat","method":"say","arguments":{"to":"all","times":9007199254740992}}"#,
            ),
            format!("psibase.json: install: step 2: arguments: \"times\" holds {too_far}"),
        ));
        each_is_refused(&cases);
    }

    #[test]
    fn a_member_written_twice_is_refused_wherever_it_is() {
        let cases = [
            (
                r#"{"account":"a","account":"b"}"#.to_string(),
                r#""account" is written twice"#,
            ),
            (
                r#"{"site":{"single-page":true,"single-page":false}}"#.to_string(),
                r#"site: "single-page" is written twice"#,
            ),
            (
                r#"{"account":"a","code":{"server/a.wasm":"","server/a.wasm":"+1"}}"#.to_string(),
                r#"code: "server/a.wasm" is written twice"#,
            ),
            (
                r#"{"dependencies":{"tokens":{},"tokens":{}}}"#.to_string(),
                r#"dependencies: "tokens" is written twice"#,
            ),
            (
                r#"{"dependencies":{"tokens":{"reason":"a","reason":"b"}}}"#.to_string(),
                r#"dependencies: "tokens": "reason" is written twice"#,
            ),
            (
                with_steps(r#"{"service":"chat","method":"init","method":"wipe"}"#),
                r#"install: step 1: "method" is written twice"#,
            ),
            (
                with_arguments(r#"{"to":"alice","to":"mallory"}"#),
                r#"install: step 1: arguments: "to" is written twice"#,
            ),
            (
                with_arguments(r#"{"to":{"room":"a","room":"b"}}"#),
                r#"install: step 1: arguments: "to": "room" is written twice"#,
            ),
            (
                with_arguments(r#"{"rows":[{},{"name":"a","name":"b"}]}"#),
                r#"install: step 1: arguments: "rows": entry 2: "name" is written twice"#,
            ),
            // (a name is printed with no character that moves the cursor)
            (
                with_arguments(r#"{"a\u001b[2K":1,"a\u001b[2K":2}"#),
                r#"install: step 1: arguments: "a\u{1b}[2K" is written twice"#,
            ),
        ]
        .map(|(text, said)| (text, format!("psibase.json: {said}")));
        each_is_refused(&cases);
    }

    #[test]
    fn a_list_where_members_are_read_by_name_is_refused() {
        let cases = [
            ("[]", "the file"),
            (r#"["chat"]"#, "the file"),
            (r#"{"site":[true]}"#, "site"),
            (
                r#"{"dependencies":{"tokens":["it moves tokens"]}}"#,
                r#"dependencies: "tokens""#,
            ),
            (
                r#"{"account":"chat","install":[{"service":"tokens","method":"open"},["tokens","credit",{"amount":"5"}]]}"#,
                "install: step 2",
            ),
            (
                r#"{"account":"chat","install":[{"service":"tokens","method":"open","arguments":["psi"]}]}"#,
                "install: step 1: arguments",
            ),
        ]
        .map(|(text, place)| {
            (
                text.to_string(),
                format!("psibase.json: {place} is written as a list ([...]), not as members by name ({{...}})"),
            )
        });
        each_is_refused(&cases);
    }

    #[test]
    fn a_code_file_named_for_its_kind_alone_is_refused_in_words_that_name_the_new_form() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        for (path, target) in [
            ("server/service.wasm", ""),
            ("server/query.wasm", "+1"),
            ("server/index1.wasm", "+2"),
            ("server/index252.wasm", "+253"),
            ("server/validate.wasm", "+255"),
        ] {
            let said = fault(&format!(
                r#"{{"account":"forum","code":{{"{path}":"{target}"}}}}"#
            ));
            assert!(
                said.starts_with(&format!(
                    "psibase.json: code: {path} is named for its kind alone"
                )),
                "{said}"
            );
            for new_form in [
                "server/<project>.wasm",
                "server/<project>-query.wasm",
                "server/<project>-index<N>.wasm",
                "server/<project>-validate.wasm",
            ] {
                assert!(said.contains(new_form), "{path}: {new_form}: {said}");
            }
        }
        // One such file among files that are named well is refused as well.
        assert!(fault(
            r#"{"account":"forum","code":{"server/forum.wasm":"","server/query.wasm":"+1"}}"#
        )
        .contains("server/query.wasm is named for its kind alone"));
        // A name that only BEGINS or ENDS as a kind does is a name.
        assert_eq!(
            files_of(
                r#"{"account":"a","code":{"server/services.wasm":"","server/index.wasm":"+1","server/a-service.wasm":"+2","server/indexer1.wasm":"+3"}}"#
            )
            .len(),
            4
        );
    }

    #[test]
    fn a_value_that_is_no_account_of_the_app_is_refused() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        for target in [
            "1", "+", "+0", "+01", "+256", "+1x", "a+1", " ", "+-1", "++1",
        ] {
            let said = fault(&format!(
                r#"{{"account":"a","code":{{"server/a.wasm":"{target}"}}}}"#
            ));
            assert!(
                said.contains(&format!(
                    "server/a.wasm is said to be the code of {target:?}, which is no account of the app"
                )),
                "{target:?}: {said}"
            );
        }
        // The first and the last that are.
        assert_eq!(
            files_of(r#"{"account":"a","code":{"server/a.wasm":"+1","server/b.wasm":"+255"}}"#)
                .iter()
                .map(|(sub, _)| *sub)
                .collect::<Vec<_>>(),
            [1, 255]
        );
    }

    #[test]
    fn two_files_said_to_be_the_code_of_one_account_are_refused() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        assert!(
            fault(r#"{"account":"a","code":{"server/a.wasm":"","server/b.wasm":""}}"#)
                .contains("server/a.wasm and server/b.wasm are both said to be the code of \"\"")
        );
        assert!(fault(
            r#"{"account":"a","code":{"server/a.wasm":"","server/a-query.wasm":"+1","server/z.wasm":"+1"}}"#
        )
        .contains(
            "server/a-query.wasm and server/z.wasm are both said to be the code of \"+1\""
        ));
    }

    #[test]
    fn what_the_manifest_says_is_held_to_the_folder_and_to_the_account_that_deploys_it() {
        let manifest = AppManifest::parse(FULL).unwrap();
        let wasm = b"\0asm\x01\0\0\0".to_vec();
        let csp = b"default-src 'self';frame-ancestors 'self' home.{{root}};\n".to_vec();
        let folder = || -> Vec<(String, Vec<u8>)> {
            let mut files: Vec<(String, Vec<u8>)> = vec![
                ("/psibase.json".into(), FULL.as_bytes().to_vec()),
                ("/profile.json".into(), b"{}".to_vec()),
                ("/site/index.html".into(), b"<p>forum</p>".to_vec()),
                ("/site/_spa".into(), Vec::new()),
                ("/site/_csp".into(), csp.clone()),
                ("/client/client-plugin.wasm.br".into(), b"brotli".to_vec()),
                ("/cli/cli.wasm.br".into(), b"brotli".to_vec()),
                ("/server/nodelocal.wasm".into(), wasm.clone()),
            ];
            for name in [
                "forum",
                "forum-query",
                "forum-index1",
                "forum-index2",
                "forum-validate",
            ] {
                files.push((format!("/server/{name}.wasm"), wasm.clone()));
                files.push((format!("/server/{name}.schema.json"), b"{}".to_vec()));
            }
            files
        };
        let forum = account!("forum");
        manifest.check_folder(forum, &folder()).unwrap();
        let fault = |account: AccountNumber, change: &dyn Fn(&mut Vec<(String, Vec<u8>)>)| {
            let mut files = folder();
            change(&mut files);
            manifest
                .check_folder(account, &files)
                .unwrap_err()
                .to_string()
        };
        let without = |name: &'static str| {
            move |files: &mut Vec<(String, Vec<u8>)>| files.retain(|(path, _)| path != name)
        };
        let with = |name: &'static str, bytes: &'static [u8]| {
            move |files: &mut Vec<(String, Vec<u8>)>| files.push((name.to_string(), bytes.to_vec()))
        };
        // Code built for one account does not run as another.
        assert!(fault(account!("mytasks"), &|_| {})
            .contains("was built for the account forum, not mytasks"));
        assert!(fault(forum, &without("/server/forum-query.wasm"))
            .contains("names the code file server/forum-query.wasm, and the folder has none"));
        // EACH CODE FILE HAS ITS SCHEMA BESIDE IT.
        assert!(fault(forum, &without("/server/forum-query.schema.json")).contains("the code file server/forum-query.wasm has no schema beside it: the folder must hold server/forum-query.schema.json"));
        // A compressed module under a .wasm name is not a module; one under its own name is refused by name.
        assert!(fault(forum, &|files| files
            .iter_mut()
            .find(|(path, _)| path == "/server/forum.wasm")
            .unwrap()
            .1 = b"\x1b\x00brotli".to_vec())
        .contains("the code file server/forum.wasm is not a WebAssembly module as compiled"));
        assert!(
            fault(forum, &with("/server/forum-index3.wasm.br", b"x")).contains(
                "server/forum-index3.wasm.br is compressed code, which cannot be deployed yet"
            )
        );
        // A .WASM UNDER server/ THE MANIFEST DOES NOT NAME, whatever it is
        // called and however deep: the manifest alone says what is code, so
        // nothing that could be code is carried unsaid.
        for unsaid in [
            "/server/forum-index3.wasm",
            "/server/other.wasm",
            "/server/service.wasm",
            "/server/kept/forum.wasm",
        ] {
            let said = fault(forum, &|files| {
                files.push((unsaid.to_string(), b"\0asm".to_vec()))
            });
            assert!(
                said.contains(&format!(
                    "the folder holds the code file {}, and psibase.json does not name it",
                    &unsaid[1..]
                )),
                "{unsaid}: {said}"
            );
        }
        // What is under server/ and is no .wasm is carried, and so is a
        // .wasm that is not under server/. (The node-local service, which
        // the folder above holds, is carried too: it is nobody's code.)
        let mut carried = folder();
        carried.push(("/server/notes.txt".to_string(), b"x".to_vec()));
        carried.push(("/site/game.wasm".to_string(), b"\0asm".to_vec()));
        manifest.check_folder(forum, &carried).unwrap();
        assert!(carried
            .iter()
            .any(|(path, _)| path == "/server/nodelocal.wasm"));
        // The settings are the files.
        assert!(fault(forum, &without("/site/_spa"))
            .contains("says single-page is true, and the folder has no file site/_spa"));
        assert!(fault(forum, &without("/site/_csp")).contains(
            "content-policy is not the text of the folder's file site/_csp (there is no such file)"
        ));
        assert!(fault(forum, &|files| files
            .iter_mut()
            .find(|(path, _)| path == "/site/_csp")
            .unwrap()
            .1 = b"default-src 'none';".to_vec())
        .contains("(they differ)"));
        let pages = AppManifest::parse("{}").unwrap();
        assert!(pages
            .check_folder(
                account!("anyone"),
                &[("/site/index.html".to_string(), b"x".to_vec())]
            )
            .is_ok());
        assert!(pages
            .check_folder(
                account!("anyone"),
                &[
                    ("/site/index.html".to_string(), b"x".to_vec()),
                    ("/site/_spa".to_string(), Vec::new())
                ]
            )
            .unwrap_err()
            .to_string()
            .contains("says single-page is false, and the folder has a file site/_spa"));
    }

    fn method(name: &str) -> MethodNumber {
        MethodNumber::from(name)
    }

    fn names(actions: &[Action]) -> Vec<(String, String)> {
        actions
            .iter()
            .map(|action| (action.sender.to_string(), action.method.to_string()))
            .collect()
    }

    #[test]
    fn a_deploy_is_one_transaction_of_a_consent_for_each_changed_code_file_and_the_deploy() {
        let manifest = AppManifest::parse(r#"{"account":"forum","code":{"server/forum.wasm":"","server/forum-query.wasm":"+1","server/forum-index1.wasm":"+2","server/forum-validate.wasm":"+255"}}"#).unwrap();
        let app = account!("forum");
        let state = |runs: [Option<Digest>; 4]| -> Vec<CodeState> {
            manifest
                .code_files()
                .into_iter()
                .zip(runs)
                .enumerate()
                .map(|(i, ((sub, name), runs))| CodeState {
                    sub,
                    name,
                    hash: [i as u8 + 1; 32],
                    runs,
                })
                .collect()
        };

        // THE FIRST DEPLOY: nothing runs. The sub-accounts are made, the query service is registered, everything is consented to.
        let first = deploy_actions(app, "/forum-1", &manifest, &state([None, None, None, None]));
        let m = |sender: &str, name: &str| (sender.to_string(), method(name).to_string());
        assert_eq!(
            names(&first),
            vec![
                m("forum", "authCode"),
                m("forum", "preapproveAcc"),
                m("forum", "newAccount"),
                m("forum", "registerServer"),
                m("forum", "authCode"),
                m("forum", "preapproveAcc"),
                m("forum", "newAccount"),
                m("forum", "authCode"),
                m("forum", "preapproveAcc"),
                m("forum", "newAccount"),
                m("forum", "authCode"),
                m("forum", "deploy")
            ]
        );
        let consents: Vec<(AccountNumber, Digest, u8, u8)> = first
            .iter()
            .filter(|action| action.method == method("authCode"))
            .map(|action| psio::from_pssz(&action.rawData).unwrap())
            .collect();
        assert_eq!(
            consents,
            vec![
                (app, [1; 32], 0, 0),
                (account!("forum+1"), [2; 32], 0, 0),
                (account!("forum+2"), [3; 32], 0, 0),
                (account!("forum+255"), [4; 32], 0, 0)
            ]
        );
        let (folder, code, site): (String, Vec<ipfs::CodeFile>, bool) =
            psio::from_pssz(&first.last().unwrap().rawData).unwrap();
        assert_eq!((folder.as_str(), site), ("/forum-1", true));
        assert_eq!(
            code.iter()
                .map(|file| (file.sub, file.name.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (0, "server/forum.wasm"),
                (1, "server/forum-query.wasm"),
                (2, "server/forum-index1.wasm"),
                (255, "server/forum-validate.wasm")
            ]
        );

        // ONLY THE SERVICE CHANGED: one consent. The deploy still names every code file: the chain skips what runs.
        let second = deploy_actions(
            app,
            "/forum-2",
            &manifest,
            &state([Some([9; 32]), Some([2; 32]), Some([3; 32]), Some([4; 32])]),
        );
        assert_eq!(
            names(&second),
            vec![m("forum", "authCode"), m("forum", "deploy")]
        );

        // ONLY PAGES CHANGED: the deploy alone.
        let third = deploy_actions(
            app,
            "/forum-3",
            &manifest,
            &state([Some([1; 32]), Some([2; 32]), Some([3; 32]), Some([4; 32])]),
        );
        assert_eq!(names(&third), vec![m("forum", "deploy")]);
        assert!(third.iter().all(|action| action.sender == app));
    }
}
