#![allow(non_snake_case)]

use crate::AccountNumber;
use anyhow::anyhow;
use percent_encoding::percent_decode;
use serde::de::DeserializeOwned;
use std::borrow::Cow;
use std::collections::HashMap;

/// An HTTP header
///
/// Note: `http-server` aborts when most services set HTTP headers. It only allows services
/// it trust to set them in order to enforce security rules.
#[derive(
    Debug,
    Default,
    PartialEq,
    Eq,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct HttpHeader {
    /// Name of header, e.g. "Content-Security-Policy"
    pub name: String,

    /// Value of header
    pub value: psio::pssz::RawString,
}

impl HttpHeader {
    pub fn new(name: &str, value: &str) -> Self {
        HttpHeader {
            name: name.to_string(),
            value: value.into(),
        }
    }
    pub fn matches(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }
}

/// HTTP Status codes
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[repr(u16)]
pub enum HttpStatus {
    Ok = 200,
    MovedPermanently = 301,
    Found = 302,
    NotModified = 304,
    Unauthorized = 401,
    Forbidden = 403,
    NotFound = 404,
    MethodNotAllowed = 405,
    NotAcceptable = 406,
    UnsupportedMediaType = 415,
    TooManyRequests = 429,
    InternalServerError = 500,
    ServiceUnavailable = 503,
}

/// An HTTP Request
///
/// Most services receive this via their [serveSys](crate::server_interface::ServerActions::serveSys)
/// action. The `http-server` service receives it via its `serve` exported function.

#[derive(
    Debug,
    Default,
    PartialEq,
    Eq,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HttpRequest {
    /// Fully-qualified domain name
    pub host: String,

    /// "GET" or "POST"
    pub method: String,

    /// Absolute path, e.g. "/index.js"
    pub target: psio::pssz::RawString,

    /// "application/json", "text/html", ...
    pub contentType: String,

    /// HTTP Headers
    pub headers: Vec<HttpHeader>,

    /// Request body, e.g. POST data
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn path<'a>(&'a self) -> Cow<'a, str> {
        // Borrowed from the request: a target that is not UTF-8 has no path.
        let target = self.target.to_str().unwrap_or_default();
        let encoded = target.split_once('?').map_or(target, |s| s.0);
        return percent_decode(encoded.as_bytes()).decode_utf8_lossy();
    }
    pub fn query(&self) -> HashMap<String, String> {
        let target = self.target.to_string_lossy();
        let encoded = target.split_once('?').map_or("", |s| s.1);
        return form_urlencoded::parse(encoded.as_bytes())
            .into_owned()
            .collect();
    }
    pub fn get_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|h| h.matches(name))
            .and_then(|h| h.value.to_str().ok())
    }
}

pub struct HttpBody {
    pub contentType: String,
    pub body: Vec<u8>,
}

impl HttpBody {
    pub fn json(data: &str) -> Self {
        HttpBody {
            contentType: "application/json".into(),
            body: data.to_string().into_bytes().into(),
        }
    }
    pub fn graphql(query: &str) -> Self {
        HttpBody {
            contentType: "application/graphql".into(),
            body: query.to_string().into_bytes().into(),
        }
    }
}

/// An HTTP reply
///
/// Services return this from their [serveSys](crate::server_interface::ServerActions::serveSys) action.
#[derive(
    Debug,
    Default,
    PartialEq,
    Eq,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HttpReply {
    #[psio(default = 200)]
    pub status: u16,

    /// "application/json", "text/html", ...
    pub contentType: String,

    /// Response body
    pub body: Vec<u8>,

    /// HTTP Headers
    pub headers: Vec<HttpHeader>,
}

/// The header of a reply whose body the node sends from rows of the
/// chain's state ([HttpRows]). The node removes it.
pub const SEND_ROWS_HEADER: &str = "X-Psibase-Send-Rows";

/// One row of an [HttpRows] reply.
#[derive(
    Debug,
    Default,
    PartialEq,
    Eq,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HttpRow {
    /// The database, a [DbId](crate::DbId) as a number. The node accepts
    /// `Service` and `WriteOnly`.
    pub db: u32,
    /// The whole key of the row in that database: a handle's prefix
    /// followed by the key passed with it.
    pub key: Vec<u8>,
}

/// A reply whose body is the values of rows, one after the other
/// (gofractally/psibase#2431): a file kept as chunks.
///
/// A query service does not build such a body. It answers with status 200,
/// the content type and headers of the whole file, the header
/// [SEND_ROWS_HEADER] with the value `1`, and this record, packed, as the
/// body. The node sends the headers and then the rows' values as fast as
/// the client takes them, a row at a time. It answers `Range`, `If-Range`,
/// `If-None-Match` (against the reply's `ETag`) and `HEAD` itself.
///
/// The rows must be ones whose value never changes while the key exists
/// (content named by its hash): the node reads each when it is about to
/// send it, at the state published then.
#[derive(
    Debug,
    Default,
    PartialEq,
    Eq,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[allow(non_snake_case)]
pub struct HttpRows {
    /// The bytes of the whole body.
    pub size: u64,
    /// Every row but the last holds exactly this many bytes; the last
    /// holds the rest (at least one byte).
    pub rowSize: u64,
    /// The rows, in order: `ceil(size / rowSize)` of them.
    pub rows: Vec<HttpRow>,
}

impl HttpReply {
    pub fn text(self) -> Result<String, anyhow::Error> {
        Ok(String::from_utf8(self.body)?)
    }
    pub fn json<T: DeserializeOwned>(self) -> Result<T, anyhow::Error> {
        if self.status != 200 {
            let status = self.status;
            // The reason, when the answer has one: the words of a refusal
            // (host-api.md, section 16: a JSON object with `text`; or
            // plain words, `text/plain`), or a page's text.
            let json = self.contentType == "application/json";
            if json || self.contentType == "text/html" || self.contentType == "text/plain" {
                if let Ok(msg) = self.text() {
                    let msg = if json {
                        serde_json::from_str::<serde_json::Value>(&msg)
                            .ok()
                            .and_then(|v| v.get("text")?.as_str().map(str::to_string))
                            .unwrap_or(msg)
                    } else {
                        msg
                    };
                    Err(anyhow!("Request returned {} {}", status, msg))?
                }
            }
            return Err(anyhow!("Request returned {}", status));
        }
        Ok(serde_json::de::from_str(&self.text()?)?)
    }
}

struct Origin {
    scheme: String,
    host: String,
}

impl Origin {
    fn new(url: &str) -> Self {
        let mut scheme = String::new();
        let mut host = String::new();
        if let Some(pos) = url.find("://") {
            scheme = url[..pos].to_string();
            let after_scheme = &url[pos + 3..];
            if let Some(colon_pos) = after_scheme.rfind(':') {
                if !after_scheme[..colon_pos].contains(']') {
                    host = after_scheme[..colon_pos].to_string();
                } else {
                    host = after_scheme.to_string();
                }
            } else {
                host = after_scheme.to_string();
            }
        }
        Origin { scheme, host }
    }

    fn is_secure(&self) -> bool {
        self.scheme == "https" || self.host == "localhost" || self.host.ends_with(".localhost")
    }

    fn is_service(&self, root_host: &str, account: AccountNumber) -> bool {
        self.is_secure() && self.host == format!("{}.{}", account, root_host)
    }

    fn is_subdomain(&self, root_host: &str) -> bool {
        self.is_secure()
            && (self.host == root_host || self.host.ends_with(&format!(".{}", root_host)))
    }
}

pub fn root_host(req: &HttpRequest, host_is_subdomain: bool) -> &str {
    if host_is_subdomain {
        let pos = req.host.find('.').expect("Subdomain expected");
        &req.host[pos + 1..]
    } else {
        &req.host
    }
}

pub fn allow_cors_for_account(
    req: &HttpRequest,
    account: AccountNumber,
    host_is_subdomain: bool,
) -> Vec<HttpHeader> {
    if let Some(o) = req.get_header("origin") {
        let origin = Origin::new(o);
        if origin.is_service(root_host(req, host_is_subdomain), account) {
            return allow_cors_with_origin(o);
        }
    }
    Vec::new()
}

pub fn allow_cors_for_subdomains(req: &HttpRequest, host_is_subdomain: bool) -> Vec<HttpHeader> {
    if let Some(origin) = req.get_header("origin") {
        let origin_obj = Origin::new(origin);
        if origin_obj.is_subdomain(root_host(req, host_is_subdomain)) {
            return allow_cors_with_origin(origin);
        }
    }
    Vec::new()
}

pub fn allow_cors_with_origin(origin: &str) -> Vec<HttpHeader> {
    vec![
        HttpHeader::new("Access-Control-Allow-Origin", origin),
        HttpHeader::new("Access-Control-Allow-Methods", "POST, GET, OPTIONS, HEAD"),
        HttpHeader::new("Access-Control-Allow-Headers", "*"),
    ]
}

#[cfg(test)]
mod reply_error_tests {
    use super::*;

    fn reply(status: u16, content_type: &str, body: &str) -> HttpReply {
        HttpReply {
            status,
            contentType: content_type.into(),
            body: body.as_bytes().to_vec().into(),
            headers: Vec::new(),
        }
    }

    #[test]
    fn a_refusal_gives_its_words() {
        let body = r#"{"cause":"service","error":{"trxId":"","bytes":"6e6f"},"text":"no"}"#;
        let e = reply(500, "application/json", body)
            .json::<serde_json::Value>()
            .unwrap_err();
        assert_eq!(e.to_string(), "Request returned 500 no");
    }

    #[test]
    fn json_that_is_no_refusal_is_given_whole() {
        let e = reply(404, "application/json", "[1]")
            .json::<serde_json::Value>()
            .unwrap_err();
        assert_eq!(e.to_string(), "Request returned 404 [1]");
    }

    // A refusal in plain words is `text/plain` (the chain's HTTP service
    // and transact's server answer so): its words are the reason, as a
    // page's text is.
    #[test]
    fn a_refusal_in_plain_words_gives_its_words() {
        let e = reply(400, "text/plain", "Login failed")
            .json::<serde_json::Value>()
            .unwrap_err();
        assert_eq!(e.to_string(), "Request returned 400 Login failed");
        let e = reply(404, "text/html", "no such page")
            .json::<serde_json::Value>()
            .unwrap_err();
        assert_eq!(e.to_string(), "Request returned 404 no such page");
    }

    // An answer of any other type gives the status alone: its bytes are
    // not taken for words.
    #[test]
    fn an_answer_of_another_type_gives_the_status_alone() {
        let e = reply(400, "application/octet-stream", "Login failed")
            .json::<serde_json::Value>()
            .unwrap_err();
        assert_eq!(e.to_string(), "Request returned 400");
    }
}
