//! AN APP'S SETTINGS FOR A USER, THE DOCUMENT: the Rust form of what the
//! page library's `openSettings` keeps
//! (packages/user/CommonApi/common/packages/common-lib/src/settings.ts).
//!
//! What an app keeps for a user is one file in the user's own files,
//! `apps/<app>/<name>`, whose bytes the user's vault sealed
//! ([`crate::host::app_seal`]) and opens ([`crate::host::app_open`]). What
//! was sealed is this document, as text:
//!
//! ```text
//!   {"v":1,"at":<ms>,"values":{ ...the app's own members... }}
//! ```
//!
//! `at`: when it was last changed, in milliseconds since 1970 (a browser's
//! `Date.now()`). `values`: the app's own members, each any JSON value. A
//! page writes it with `JSON.stringify`; a module in Rust reads and
//! changes it HERE, so that a page and a terminal view of one app keep one
//! file and neither loses what the other wrote.
//!
//! THE RULE OF A CHANGE ([`Document::with`]): one member of `values` gets
//! its new value, `at` moves on, and EVERY OTHER BYTE IS PUT BACK AS IT WAS
//! FOUND: the members this module's build does not know, their order,
//! their spelling. Nothing here reads the other members into values and
//! writes them out again.
//!
//! This is the document only. It seals nothing, opens nothing and reaches
//! no file: a module does those with the host calls beside this file and
//! with its own plugin's two methods for the file's bytes (as `home`'s
//! `settings_read` and `settings_write`).

use psio::json::{JsonText, JsonTextError, Reader, Writer};

/// Why bytes are not a settings document, or a value is not one that can
/// be put in one: in words, for a developer. A person is told by the
/// module, in its own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotADocument(String);

impl std::fmt::Display for NotADocument {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotADocument {}

/// The only version there is ([`Document`]'s `v`).
const VERSION: u64 = 1;

/// A settings document, read ([`Document::read`]) or not written yet
/// ([`Document::new`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    text: String,
    at: u64,
    /// Where the number of `at` stands in `text`.
    at_span: (usize, usize),
    /// Where the `}` that closes `values` stands.
    values_close: usize,
    /// The members of `values`, in the order written.
    members: Vec<Member>,
}

/// A member of `values`: its name, and where its value stands in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Member {
    name: String,
    start: usize,
    end: usize,
}

/// What one pass over the text finds.
#[derive(Default)]
struct Scan {
    v: Option<u64>,
    at: Option<(u64, usize, usize)>,
    values: Option<(usize, Vec<Member>)>,
}

type Read<T> = std::result::Result<T, JsonTextError>;

impl JsonText for Scan {
    fn write_json(&self, w: &mut Writer) -> Read<()> {
        Err(w.err("a pass over a settings document has no text"))
    }
    fn read_json(r: &mut Reader<'_>) -> Read<Self> {
        let mut scan = Scan::default();
        r.begin(b'{', "it is not an object")?;
        if !r.take(b'}') {
            loop {
                let name = r.key()?;
                r.ws();
                let start = r.position();
                // (A member named twice: `JSON.parse` would take the last, and no writer of
                // this document writes one twice. Not taken, so that nothing is changed in
                // the wrong place.)
                let twice = match name.as_ref() {
                    "v" => scan.v.replace(u64::read_json(r)?).is_some(),
                    "at" => {
                        let at = u64::read_json(r)?;
                        scan.at.replace((at, start, r.position())).is_some()
                    }
                    "values" => scan.values.replace(values(r)?).is_some(),
                    _ => {
                        r.skip_unknown()?;
                        false
                    }
                };
                if twice {
                    return Err(r.err_at(start, "a member is there twice"));
                }
                if r.object_next()? {
                    break;
                }
            }
        }
        r.end_object();
        Ok(scan)
    }
}

/// The members of `values` and where its closing `}` stands.
fn values(r: &mut Reader<'_>) -> Read<(usize, Vec<Member>)> {
    let mut members: Vec<Member> = Vec::new();
    r.begin(b'{', "`values` is not an object")?;
    if !r.take(b'}') {
        loop {
            let name = r.key()?.into_owned();
            r.ws();
            let start = r.position();
            r.skip_unknown()?;
            let end = r.position();
            if members.iter().any(|member| member.name == name) {
                return Err(r.err_at(start, "a member of `values` is there twice"));
            }
            members.push(Member { name, start, end });
            if r.object_next()? {
                break;
            }
        }
    }
    r.end_object();
    Ok((r.position() - 1, members))
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// What there is before anything was set: no member, and `at` 0, as
    /// `openSettings` holds for a user who has no file yet.
    pub fn new() -> Document {
        Document::read(br#"{"v":1,"at":0,"values":{}}"#).expect("the empty document is one")
    }

    /// The document in `plain`: what the vault opened. Taken only where it
    /// is one JSON object with `v` 1, `at` a whole number, and `values` an
    /// object, no member of which is there twice. A member beside those
    /// three is left where it is.
    pub fn read(plain: &[u8]) -> Result<Document, NotADocument> {
        let not = |why: String| NotADocument(format!("not a settings document: {why}"));
        let text = std::str::from_utf8(plain).map_err(|e| not(e.to_string()))?;
        let scan: Scan = psio::from_json(text).map_err(|e| not(e.to_string()))?;
        match scan.v {
            Some(VERSION) => {}
            Some(other) => return Err(not(format!("its version is {other}, not {VERSION}"))),
            None => return Err(not("it has no `v`".into())),
        }
        let (at, start, end) = scan.at.ok_or_else(|| not("it has no `at`".into()))?;
        let (values_close, members) = scan
            .values
            .ok_or_else(|| not("it has no `values`".into()))?;
        Ok(Document {
            text: text.to_string(),
            at,
            at_span: (start, end),
            values_close,
            members,
        })
    }

    /// The document's bytes: what the vault is asked to seal.
    pub fn bytes(&self) -> &[u8] {
        self.text.as_bytes()
    }

    /// When it was last changed (milliseconds since 1970; 0: never).
    pub fn at(&self) -> u64 {
        self.at
    }

    /// The value of the member `name` of `values` as the JSON text it was
    /// written as. None: there is no such member.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.members
            .iter()
            .find(|member| member.name == name)
            .map(|member| &self.text[member.start..member.end])
    }

    /// The value of the member `name` where it is a JSON string. None:
    /// there is no such member, or its value is something else
    /// ([`Document::value`] tells the two apart).
    pub fn string(&self, name: &str) -> Option<String> {
        psio::from_json::<String>(self.value(name)?).ok()
    }

    /// `text` as the JSON string it is written as in a document.
    pub fn json_string(text: &str) -> String {
        psio::to_json(&text.to_string())
    }

    /// THE DOCUMENT WITH ONE MEMBER CHANGED: `name` of `values` has the
    /// value `json` (one JSON value, as text: [`Document::json_string`]
    /// for a string), and `at` is `now_ms`, or one more than it was where
    /// the clock here is behind that (as `openSettings` does: a change is
    /// always later than what it changes). A member that was there keeps
    /// its place; a new one is the last. Every other byte is as it was.
    ///
    /// A caller that finds the value there already ([`Document::value`])
    /// writes nothing, as `openSettings` writes nothing for a change that
    /// changes nothing.
    pub fn with(&self, name: &str, json: &str, now_ms: u64) -> Result<Document, NotADocument> {
        if let Err(e) = psio::from_json::<psio::JsonValue>(json) {
            return Err(NotADocument(format!("not a value for `{name}`: {e}")));
        }
        let at = now_ms.max(self.at.saturating_add(1)).to_string();
        let member = match self.members.iter().find(|member| member.name == name) {
            Some(member) => (member.start, member.end, json.to_string()),
            None => {
                let comma = if self.members.is_empty() { "" } else { "," };
                let added = format!("{comma}{}:{json}", Self::json_string(name));
                (self.values_close, self.values_close, added)
            }
        };
        // (The place further on in the text first, so that the other one still stands where
        // it was found.)
        let mut places = [(self.at_span.0, self.at_span.1, at), member];
        places.sort_by_key(|place| std::cmp::Reverse(place.0));
        let mut text = self.text.clone();
        for (start, end, new) in places {
            text.replace_range(start..end, &new);
        }
        Document::read(text.as_bytes())
    }
}
