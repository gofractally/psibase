//! The settings document (`src/settings.rs`) held against what the page
//! library writes.
//!
//! Every line of `data/settings-documents.jsonl` is the text `openSettings`
//! (packages/user/CommonApi/common/packages/common-lib/src/settings.ts)
//! handed its vault to seal: `data/settings-documents.mjs` runs it and
//! writes the file, and nothing here or there writes a document itself.
//! The lines, and the clock each was written at:
//!
//!   1  the members the dock keeps and one no reader knows, at CLOCK
//!   2  line 1 after `set({appearance: "light"})` at LATER
//!   3  a document in which no appearance was chosen, at CLOCK
//!   4  line 3 after `set({appearance: "auto"})` on a clock set to BEHIND
//!   5  the first `set({appearance: "dark"})` of a user with no file, at CLOCK

use psibase_client_plugin::settings_document::Document;

const WRITTEN: &str = include_str!("data/settings-documents.jsonl");
const CLOCK: u64 = 1_766_361_600_000;
const LATER: u64 = 1_766_361_660_000;
const BEHIND: u64 = 1_700_000_000_000;

/// Line `n` of the file, as `openSettings` wrote it.
fn written(n: usize) -> &'static str {
    WRITTEN.lines().nth(n - 1).expect("the file has that line")
}

fn read(text: &str) -> Document {
    Document::read(text.as_bytes()).expect("a settings document")
}

/// The text of `document` after one change, or why there is none.
fn changed(document: &Document, name: &str, json: &str, now_ms: u64) -> Result<String, String> {
    match document.with(name, json, now_ms) {
        Ok(next) => Ok(String::from_utf8(next.bytes().to_vec()).expect("text")),
        Err(e) => Err(e.to_string()),
    }
}

/// Why `text` is not a document.
fn refused(text: &str) -> String {
    match Document::read(text.as_bytes()) {
        Ok(_) => "(it was read)".into(),
        Err(e) => e.to_string(),
    }
}

#[test]
fn what_open_settings_wrote_is_read_as_it_was_written() {
    let all = read(written(1));
    assert_eq!(all.at(), CLOCK);
    // The member no reader knows, which stands after text that is not ASCII: byte for byte.
    assert_eq!(
        all.value("x-later"),
        Some(r#"{"ratio":0.25,"big":9007199254740991,"line":"a\tb\\c","none":null,"on":true}"#)
    );
    // A string is read as its text; a member that is something else is no string.
    assert_eq!(
        (
            all.string("appearance").as_deref(),
            all.string("favourites")
        ),
        (Some("dark"), None)
    );
}

#[test]
fn a_change_is_written_as_open_settings_writes_it() {
    // A member that is there keeps its place, and `at` is the clock's.
    assert_eq!(
        changed(&read(written(1)), "appearance", r#""light""#, LATER).as_deref(),
        Ok(written(2))
    );
    // A member that is not there is the last, and a clock that is behind moves `at` on by one.
    assert_eq!(
        changed(&read(written(3)), "appearance", r#""auto""#, BEHIND).as_deref(),
        Ok(written(4))
    );
    // The first change of a user who has no file.
    assert_eq!(
        changed(&Document::new(), "appearance", r#""dark""#, CLOCK).as_deref(),
        Ok(written(5))
    );
}

#[test]
fn every_other_byte_is_put_back_as_it_was_found() {
    // Written by hand as no page writes it: blanks, a member beside the three, `at` after `values`,
    // numbers and a doubled name inside members this build does not read.
    let found = concat!(
        "{ \"later\" : [1e3, -0.0, {\"a\":1,\"a\":2}],\n",
        "  \"values\" : { \"x\" : 1.50 ,\t\"appearance\" : \"dark\" , \"y\":null } ,\n",
        " \"at\" : 41 , \"v\" : 1 }\n",
    );
    let wanted = concat!(
        "{ \"later\" : [1e3, -0.0, {\"a\":1,\"a\":2}],\n",
        "  \"values\" : { \"x\" : 1.50 ,\t\"appearance\" : \"light\" , \"y\":null } ,\n",
        " \"at\" : 42 , \"v\" : 1 }\n",
    );
    assert_eq!(
        changed(&read(found), "appearance", r#""light""#, 7).as_deref(),
        Ok(wanted)
    );
}

#[test]
fn what_is_not_the_document_is_not_read() {
    assert_eq!(
        refused(r#"{"v":2,"at":1,"values":{}}"#),
        "not a settings document: its version is 2, not 1"
    );
    assert_eq!(
        refused(r#"{"at":1,"values":{}}"#),
        "not a settings document: it has no `v`"
    );
    assert_eq!(
        refused(r#"{"v":1,"values":{}}"#),
        "not a settings document: it has no `at`"
    );
    assert_eq!(
        refused(r#"{"v":1,"at":1}"#),
        "not a settings document: it has no `values`"
    );
    assert_eq!(
        refused(r#"{"v":1,"at":1,"values":["dark"]}"#),
        "not a settings document: `values` is not an object (at byte 23 of json)"
    );
    assert_eq!(
        refused(r#"{"v":1,"at":1,"at":2,"values":{}}"#),
        "not a settings document: a member is there twice (at byte 19 of json)"
    );
    assert_eq!(
        refused(r#"{"v":1,"at":1,"values":{"a":1,"a":2}}"#),
        "not a settings document: a member of `values` is there twice (at byte 34 of json)"
    );
    // `at` is a number in what a page writes: text that says one is not taken for it.
    assert!(Document::read(br#"{"v":1,"at":"1","values":{}}"#).is_err());
}

#[test]
fn a_value_that_is_not_one_value_is_not_written() {
    let held = read(written(3));
    assert_eq!(
        changed(&held, "appearance", r#""dark","at":0"#, LATER),
        Err(
            "not a value for `appearance`: json: trailing bytes after value (at byte 6 of json)"
                .into()
        )
    );
}
