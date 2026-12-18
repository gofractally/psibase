//! A listing's files, read from the app's deployed folder in the file
//! store, and what the chain says of the app's account.
//!
//! The file store gives its rows to nobody but itself, so everything here
//! is asked of its query service: `resolve` (what a path names: one read
//! for each name) and `serveSite` (a file's bytes). Only files of ONE
//! chunk are read, each within the bound of the convention.

use appstore::tables::Listing;
use psibase::services::{accounts, auth_delegate, auth_sig};
use psibase::{AccountNumber, HttpHeader, HttpReply, HttpRequest, ServiceWrapper};

/// The bounds of the convention (`STORE.md`), in bytes as stored.
pub const MAX_ABOUT: u64 = 32 * 1024;
pub const MAX_MANIFEST: u64 = 16 * 1024;
/// An icon and a banner are small hand-written SVG (`ICONS.md`).
pub const MAX_ICON: u64 = 3072;
pub const MAX_BANNER: u64 = 6144;
pub const MAX_SHOT: u64 = 256 * 1024;
pub const MAX_SHOTS: u32 = 6;
/// The signer module of a key type (gofractally/psibase#2554): one chunk of
/// the file store, as every file read here is, so 1 MiB: stored, and as
/// the module it is once decompressed. (The P-384 module is about 155 KB.)
pub const MAX_SIGNER: u64 = 1024 * 1024;
/// The vectors a loader checks a signer module against.
pub const MAX_SIGNER_VECTORS: u64 = 64 * 1024;
pub const MAX_LINK: usize = 200;
pub const MAX_DEPENDENCIES: usize = 16;
pub const MAX_REASON: usize = 160;

// THE LAYOUT OF A LISTING IN THE DEPLOYED FOLDER (`STORE.md`). Every name
// is said here and nowhere else: a rename or a move is this block.

/// The app's profile: its name, one line, category and links. A small
/// file of its own, apart from the deploy manifest.
pub const PROFILE: &str = "profile.json";
/// The deploy manifest, read here for `dependencies` only: the first of
/// these the folder has. (`psibase.json` is its settled name; the deploy
/// command of this tree still writes `app.json`.)
pub const MANIFESTS: &[&str] = &["psibase.json", "app.json"];
/// The app's terms of service, in markdown: the app's own words, shown by
/// the store under the same rules as the description.
pub const TERMS: &str = "terms-of-service.md";
/// The description, in markdown.
pub const ABOUT: &str = "appstore/listing.md";
/// The icon and the banner: SVG, and nothing else.
pub const ICON: &str = "appstore/img/icon.svg";
pub const BANNER: &str = "appstore/img/banner.svg";
/// A screenshot `n`: `appstore/img/screenshot-<n>.webp`, `.png` or `.jpg`.
pub const SHOT_KINDS: &[(&str, &str)] = &[
    ("webp", "image/webp"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
];
pub fn shot_name(n: u32, ending: &str) -> String {
    format!("appstore/img/screenshot-{n}.{ending}")
}
/// A key type's signer module and its vectors (the listing of a verify
/// service): at the TOP of the listed folder.
pub const SIGNER: &str = "signer.wasm";
pub const SIGNER_VECTORS: &str = "signer-vectors.json";

fn resolve(app: AccountNumber, folder: &str, path: &str) -> Option<r_ipfs::Resolved> {
    r_ipfs::Wrapper::call().resolve(app, folder.to_string(), path.to_string())
}

/// Whether the row is true (`appstore::listing_true`): the account has a
/// site, and the folder it listed is still where it was and what it was.
pub fn is_true(row: &Listing) -> bool {
    let id = |folder: &str| {
        resolve(row.app, folder, "")
            .filter(|found| found.kind == "folder")
            .map(|found| found.handle)
    };
    appstore::listing_true(row, id("site").as_deref(), id(&row.folder).as_deref())
}

/// Whether the listed folder is still where it was and what it was: only
/// then are its files the listing's.
fn folder_holds(row: &Listing) -> bool {
    resolve(row.app, &row.folder, "")
        .is_some_and(|folder| folder.kind == "folder" && folder.handle == row.folder_id)
}

/// The file `name` of the listed folder, if it is a file of one chunk of
/// at most `most` stored bytes.
fn file(row: &Listing, name: &str, most: u64) -> Option<r_ipfs::Resolved> {
    resolve(row.app, &row.folder, name)
        .filter(|found| found.kind == "file" && found.single_chunk && found.size <= most)
}

/// The stored bytes of such a file, as the file store answers them.
fn stored(row: &Listing, name: &str, request: &HttpRequest) -> Option<HttpReply> {
    let ask = HttpRequest {
        host: request.host.clone(),
        method: request.method.clone(),
        target: format!("/{name}").into(),
        contentType: String::new(),
        body: Vec::new().into(),
        headers: vec![HttpHeader::new("Accept-Encoding", "br")],
    };
    r_ipfs::Wrapper::call()
        .serveSite(row.app, row.folder.clone(), ask)
        .filter(|reply| reply.status == 200)
}

/// The bytes of such a file: decompressed if it was stored compressed, and
/// within `most` bytes either way.
fn bytes(row: &Listing, name: &str, most: u64) -> Option<Vec<u8>> {
    if !folder_holds(row) {
        return None;
    }
    let found = file(row, name, most)?;
    let get = HttpRequest {
        host: String::new(),
        method: "GET".into(),
        target: "/".into(),
        contentType: String::new(),
        body: Vec::new().into(),
        headers: Vec::new(),
    };
    let bytes: Vec<u8> = stored(row, name, &get)?.body.into();
    if found.encoding == "br" {
        ipfs_core::compress::decompress(&bytes, most as usize)
    } else {
        Some(bytes)
    }
}

/// The text of such a file.
fn text(row: &Listing, name: &str, most: u64) -> Option<String> {
    String::from_utf8(bytes(row, name, most)?).ok()
}

pub fn about(row: &Listing) -> String {
    text(row, ABOUT, MAX_ABOUT).unwrap_or_default()
}

/// The terms of service; "" where the folder has none.
pub fn terms(row: &Listing) -> String {
    text(row, TERMS, MAX_ABOUT).unwrap_or_default()
}

/// Whether the text is an SVG the store will show (`ICONS.md`): drawing
/// only. No script, no embedded picture or page, no text or font, no
/// style sheet, no link, no animation, and nothing from outside the file:
/// the only reference allowed is `url(#…)` to something of the file
/// itself. The store shows it as a picture and sandboxed whatever it
/// holds; this is so that a file which tries is not shown at all.
pub fn svg_ok(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let body = lower.trim_start();
    if !body.starts_with("<svg") || !body.trim_end().ends_with("</svg>") {
        return false;
    }
    const REFUSED: &[&str] = &[
        "<script",
        "<image",
        "<foreignobject",
        "<iframe",
        "<style",
        "<text",
        "<tspan",
        "<font",
        "<use",
        "<a ",
        "<a>",
        "<animate",
        "<set",
        "<!doctype",
        "<!entity",
        "<?",
        "href",
        "data:",
        "javascript:",
        "@import",
        "http:",
        "https:",
        "//",
    ];
    // (The one address an SVG must name is its own namespace.)
    let scanned = lower.replace("xmlns=\"http://www.w3.org/2000/svg\"", "");
    if REFUSED.iter().any(|word| scanned.contains(word)) {
        return false;
    }
    // An attribute that begins with "on" is a handler.
    if scanned
        .split(|c: char| c.is_whitespace())
        .any(|word| word.starts_with("on") && word.contains('='))
    {
        return false;
    }
    scanned
        .match_indices("url(")
        .all(|(at, _)| scanned[at + 4..].trim_start().starts_with('#'))
}

/// The listing's SVG `name`, if there is one within `most` bytes that
/// the store will show.
fn svg(row: &Listing, name: &str, most: u64) -> Option<String> {
    text(row, name, most).filter(|text| svg_ok(text))
}

pub fn icon(row: &Listing) -> Option<String> {
    svg(row, ICON, MAX_ICON)
}

pub fn banner(row: &Listing) -> Option<String> {
    svg(row, BANNER, MAX_BANNER)
}

fn shot(row: &Listing, n: u32) -> Option<(String, &'static str)> {
    SHOT_KINDS
        .iter()
        .map(|(ending, kind)| (shot_name(n, ending), *kind))
        .find(|(name, _)| file(row, name, MAX_SHOT).is_some())
}

/// The numbers of the screenshots there are: 1, 2, … up to the first
/// that is missing.
pub fn shots(row: &Listing) -> Vec<u32> {
    if !folder_holds(row) {
        return Vec::new();
    }
    (1..=MAX_SHOTS)
        .take_while(|n| shot(row, *n).is_some())
        .collect()
}

/// What the page takes of the folder's `app.json`.
#[derive(Default)]
pub struct Manifest {
    pub source: String,
    pub dependencies: Vec<(AccountNumber, String)>,
}

/// A link as the store gives it out: https, an ordinary address, bounded.
pub fn link(value: Option<&serde_json::Value>) -> String {
    let Some(text) = value.and_then(|v| v.as_str()) else {
        return String::new();
    };
    let ok = text.len() <= MAX_LINK
        && text.strip_prefix("https://").is_some_and(|rest| {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            !host.is_empty()
                && !host.contains('@')
                && host.contains('.')
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b':')
        })
        && text.bytes().all(|b| b.is_ascii_graphic());
    if ok {
        text.to_string()
    } else {
        String::new()
    }
}

/// The link to the source code of a `profile.json`.
pub fn source_of(text: &str) -> String {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return String::new();
    };
    link(json.get("links").and_then(|l| l.get("source")))
}

/// The dependencies of an `app.json`.
pub fn dependencies_of(text: &str) -> Vec<(AccountNumber, String)> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut dependencies = Vec::new();
    if let Some(map) = json.get("dependencies").and_then(|d| d.as_object()) {
        for (account, value) in map.iter().take(MAX_DEPENDENCIES) {
            let Ok(account) = AccountNumber::from_exact(account) else {
                continue;
            };
            let reason: String = value
                .get("reason")
                .and_then(|r| r.as_str())
                .unwrap_or("")
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_REASON)
                .collect();
            dependencies.push((account, reason));
        }
    }
    dependencies
}

pub fn manifest(row: &Listing) -> Manifest {
    let source = text(row, PROFILE, MAX_MANIFEST)
        .map(|text| source_of(&text))
        .unwrap_or_default();
    let dependencies = MANIFESTS
        .iter()
        .find_map(|name| text(row, name, MAX_MANIFEST))
        .map(|text| dependencies_of(&text))
        .unwrap_or_default();
    Manifest {
        source,
        dependencies,
    }
}

/// The account's own name for itself, from its Profile; "" for none.
pub fn display_name(account: AccountNumber) -> String {
    profiles::Wrapper::call()
        .getProfile(account)
        .map(|profile| {
            profile
                .display_name
                .chars()
                .filter(|c| !c.is_control())
                .take(60)
                .collect()
        })
        .unwrap_or_default()
}

/// How an app's account is controlled, as the chain has it.
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct Control {
    /// "": an ordinary account, one key: nothing is shown.
    /// "robot": no key: nobody can act as the account.
    /// "lock": more than one key.
    /// "other": anything else; `owner` and `service` say what is known.
    pub kind: String,
    /// "other": the account that controls it, where one does.
    pub owner: Option<String>,
    /// The auth service of the account.
    pub service: String,
}

/// - `auth-none` (its check always fails): "robot".
/// - `auth-sig`, the account's record there has ONE key (its owner key
///   and its active key are the same key): "".
/// - `auth-sig`, the owner key and the active key differ: "lock".
/// - `auth-delegate`: "other", owned by the account it names.
/// - anything else (`auth-any`, `auth-dyn`, `auth-recover`, an auth
///   service of somebody's own, `auth-sig` with no record): "other",
///   with no owner named.
pub fn control(account: AccountNumber) -> Control {
    let service = accounts::Wrapper::call().getAuthOf(account);
    let (kind, owner) = if service == auth_none() {
        ("robot", None)
    } else if service == auth_sig::Wrapper::SERVICE {
        match auth_sig::Wrapper::call().getRecord(account) {
            Some(record)
                if record.owner.key == record.active.key
                    && record.owner.verifier == record.active.verifier =>
            {
                ("", None)
            }
            Some(_) => ("lock", None),
            None => ("other", None),
        }
    } else if service == auth_delegate::Wrapper::SERVICE {
        (
            "other",
            auth_delegate::Wrapper::call()
                .getOwner(account)
                .map(|owner| owner.to_string()),
        )
    } else {
        ("other", None)
    };
    Control {
        kind: kind.to_string(),
        owner,
        service: service.to_string(),
    }
}

fn auth_none() -> AccountNumber {
    psibase::account!("auth-none")
}

fn not_found() -> HttpReply {
    HttpReply {
        status: 404,
        contentType: "text/plain".into(),
        body: b"Not found".to_vec().into(),
        headers: vec![
            HttpHeader::new("Cache-Control", "no-cache"),
            HttpHeader::new("X-Content-Type-Options", "nosniff"),
        ],
    }
}

/// `GET /listing/<app>/icon`, `/banner`, `/shot/<n>`, `/signer` and
/// `/signer-vectors`. None: not an address of this door.
pub fn serve(request: &HttpRequest) -> Option<HttpReply> {
    use psibase::Table;
    let path = request.path();
    let rest = path.strip_prefix("/listing/")?;
    if request.method != "GET" && request.method != "HEAD" {
        return Some(not_found());
    }
    let mut parts = rest.split('/');
    let (Some(app), Some(what), n, None) = (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Some(not_found());
    };
    let Ok(app) = AccountNumber::from_exact(app) else {
        return Some(not_found());
    };
    let Some(row) = appstore::tables::ListingTable::with_service(appstore::Wrapper::SERVICE)
        .get_index_pk()
        .get(&app)
    else {
        return Some(not_found());
    };
    if !is_true(&row) || !folder_holds(&row) {
        return Some(not_found());
    }
    // Sent as the kind its NAME says, whatever its bytes are, and
    // sandboxed: opened in a tab of its own it runs nothing.
    let headers = |tag: &str| {
        vec![
            HttpHeader::new("ETag", tag),
            HttpHeader::new("Cache-Control", "no-cache"),
            HttpHeader::new(
                "Content-Security-Policy",
                "sandbox; default-src 'none'; style-src 'unsafe-inline'",
            ),
            HttpHeader::new("X-Content-Type-Options", "nosniff"),
        ]
    };
    let unchanged = |tag: &str| {
        request.get_header("if-none-match").is_some_and(|value| {
            value
                .split(',')
                .any(|t| t.trim().trim_start_matches("W/") == tag)
        })
    };
    let name = match (what, n) {
        // An SVG is read, held to the rules, and sent as it is.
        ("icon", None) | ("banner", None) => {
            let (name, found) = if what == "icon" {
                (ICON, icon(&row))
            } else {
                (BANNER, banner(&row))
            };
            let (Some(text), Some(at)) = (found, resolve(app, &row.folder, name)) else {
                return Some(not_found());
            };
            let tag = format!("\"{}\"", at.handle);
            if unchanged(&tag) {
                return Some(HttpReply {
                    status: 304,
                    contentType: String::new(),
                    body: Vec::new().into(),
                    headers: headers(&tag),
                });
            }
            return Some(HttpReply {
                status: 200,
                contentType: "image/svg+xml".into(),
                body: text.into_bytes().into(),
                headers: headers(&tag),
            });
        }
        // A key type's signer module and its vectors: the two fixed files
        // at the top of the listed folder, sent as the bytes they are (a
        // file stored compressed is sent decompressed), under the tag of
        // the file as it is stored.
        ("signer", None) | ("signer-vectors", None) => {
            let (name, kind, most) = if what == "signer" {
                (SIGNER, "application/wasm", MAX_SIGNER)
            } else {
                (SIGNER_VECTORS, "application/json", MAX_SIGNER_VECTORS)
            };
            // What the name is, first: a file of one chunk within its
            // bound. Who has it already (its tag) is answered from that
            // alone; the bytes are read, and decompressed, only to be sent.
            let Some(at) = file(&row, name, most) else {
                return Some(not_found());
            };
            let tag = format!("\"{}\"", at.handle);
            // READABLE BY A SCRIPT OF ANY ORIGIN, these two names and no
            // other of the door: public content-addressed bytes, read
            // without credentials. A loader on another host (the Vault's
            // page, a page of another network) fetches the module and
            // keeps it by its tag, so the tag is exposed. No credentials
            // header is sent from here, and nothing on a 404.
            let headers = |tag: &str| {
                let mut all = headers(tag);
                all.push(HttpHeader::new("Access-Control-Allow-Origin", "*"));
                all.push(HttpHeader::new("Access-Control-Expose-Headers", "ETag"));
                all
            };
            if unchanged(&tag) {
                return Some(HttpReply {
                    status: 304,
                    contentType: String::new(),
                    body: Vec::new().into(),
                    headers: headers(&tag),
                });
            }
            let Some(body) = bytes(&row, name, most) else {
                return Some(not_found());
            };
            return Some(HttpReply {
                status: 200,
                contentType: kind.into(),
                body: body.into(),
                headers: headers(&tag),
            });
        }
        ("shot", Some(n)) => match n
            .parse::<u32>()
            .ok()
            .filter(|number| number.to_string() == n && shots(&row).contains(number))
            .and_then(|n| shot(&row, n))
        {
            Some(found) => found,
            None => return Some(not_found()),
        },
        _ => return Some(not_found()),
    };
    let (name, kind) = name;
    let Some(found) = resolve(app, &row.folder, &name) else {
        return Some(not_found());
    };
    let tag = format!("\"{}\"", found.handle);
    // (A screenshot is a compressed picture already: one stored compressed again is not served.)
    if found.encoding != "" {
        return Some(not_found());
    }
    if unchanged(&tag) {
        return Some(HttpReply {
            status: 304,
            contentType: String::new(),
            body: Vec::new().into(),
            headers: headers(&tag),
        });
    }
    let Some(reply) = stored(&row, &name, request) else {
        return Some(not_found());
    };
    Some(HttpReply {
        status: 200,
        contentType: kind.into(),
        body: reply.body,
        headers: headers(&tag),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_is_shown_only_if_it_is_drawing_and_names_nothing_outside_itself() {
        let ok = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><defs><linearGradient id="g"><stop offset="0" stop-color="#fff"/></linearGradient></defs><rect width="120" height="120" fill="url(#g)"/><path d="M1 2l3 4" stroke-linejoin="round"/></svg>"##;
        assert!(svg_ok(ok));
        assert!(svg_ok(&format!("\n  {ok}\n")));
        for bad in [
            r#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"></svg>"#,
            "<svg xmlns=\"http://www.w3.org/2000/svg\"\nONLOAD=\"alert(1)\"></svg>",
            r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://evil.example/x.png"/></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><image xlink:href="data:image/png;base64,AAAA"/></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="url(https://evil.example/p#x)"/></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="url( //evil.example/p)"/></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><style>@import "x.css";</style></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><text>Buy now</text></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><foreignObject><body/></foreignObject></svg>"#,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><use href="#a"/></svg>"##,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><a href="javascript:alert(1)"><rect/></a></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><animate attributeName="x"/></svg>"#,
            r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY x "y">]><svg xmlns="http://www.w3.org/2000/svg"></svg>"#,
            r#"<html><svg xmlns="http://www.w3.org/2000/svg"></svg></html>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"></svg><script>1</script>"#,
            "not an svg",
            "",
        ] {
            assert!(!svg_ok(bad), "{bad}");
        }
    }

    #[test]
    fn a_link_is_https_to_an_ordinary_host_or_it_is_nothing() {
        let l = |text: &str| link(Some(&serde_json::Value::String(text.to_string())));
        assert_eq!(
            l("https://github.com/gofractally/psibase"),
            "https://github.com/gofractally/psibase"
        );
        assert_eq!(
            l("https://example.org/terms?x=1#a"),
            "https://example.org/terms?x=1#a"
        );
        for bad in [
            "http://example.org",
            "javascript:alert(1)",
            "https://",
            "https://user@evil.example/",
            "https://evil.example\\@good.example",
            "data:text/html,x",
            "https://exa mple.org",
            "//example.org",
            "https://localhost",
            " https://example.org",
        ] {
            assert_eq!(l(bad), "", "{bad}");
        }
        assert_eq!(l(&format!("https://example.org/{}", "a".repeat(200))), "");
        assert_eq!(link(Some(&serde_json::json!(7))), "");
        assert_eq!(link(None), "");
    }

    #[test]
    fn what_is_taken_of_the_two_json_files_is_bounded_and_unknown_members_are_passed_over() {
        assert_eq!(
            source_of(
                r#"{"name":"x","links":{"source":"https://example.org/src","other":"https://x.example"},"mystery":[1,2]}"#
            ),
            "https://example.org/src"
        );
        assert_eq!(
            source_of(r#"{"links":{"source":"http://example.org/src"}}"#),
            ""
        );
        assert_eq!(source_of("not json"), "");
        let deps = dependencies_of(
            r#"{"dependencies":{"tokens":{"reason":"it moves\ntokens"},"NOT AN ACCOUNT":{},"ipfs":{}},"mystery":[1,2]}"#,
        );
        let mut names: Vec<(String, String)> = deps
            .iter()
            .map(|(a, r)| (a.to_string(), r.clone()))
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                ("ipfs".to_string(), String::new()),
                ("tokens".to_string(), "it movestokens".to_string())
            ]
        );
        assert!(dependencies_of("not json").is_empty());
        let many: String = (0..40)
            .map(|i| format!("\"a{i}\":{{}}"))
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(
            dependencies_of(&format!("{{\"dependencies\":{{{many}}}}}")).len(),
            MAX_DEPENDENCIES
        );
    }
}
