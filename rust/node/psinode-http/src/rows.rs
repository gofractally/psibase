//! A reply whose body is the values of rows of the chain's state, sent in
//! order (gofractally/psibase#2431, piece 2): a file kept as chunks.
//!
//! A query service answers with status 200, the header
//! [`psibase::SEND_ROWS_HEADER`] and a packed [`psibase::HttpRows`] as its
//! body. [`plan`] turns that and the request into what is sent: the whole
//! body, a range of it (`206`), `304`, `416`, or a refusal. The connection
//! then reads one row at a time, when the client has taken the one before
//! (`server.rs`), so a large file is never in memory.
//!
//! Each row is read at the state published when it is about to be sent:
//! nothing is held for the length of a download. The rows must therefore
//! be ones whose value does not change while the key exists (content named
//! by its hash). A row that is gone, or is not as long as the record says,
//! ends the reply: with a `500` if nothing was sent yet, by closing the
//! connection otherwise.

use crate::message::{Request, Response};
use psibase::{DbId, HttpReply, HttpRows, SEND_ROWS_HEADER};

/// The longest row a reply may name.
pub const MAX_ROW_SIZE: u64 = 8 * 1024 * 1024;
/// The most rows a reply may name.
pub const MAX_ROWS: usize = 65_536;

/// Reads a row of the state published now. `Ok(None)`: no such row.
pub type ReadRow<'a> = &'a dyn Fn(DbId, &[u8]) -> Result<Option<Vec<u8>>, String>;

/// [`ReadRow`] on a thread's handle of the database.
pub fn read_row(
    shared: &psinode_native::db::SharedDatabase,
    db: DbId,
    key: &[u8],
) -> Result<Option<Vec<u8>>, String> {
    let at_head = psinode_native::db::Database::new(shared.clone(), shared.get_head());
    let _session = at_head.start_read().map_err(|e| e.to_string())?;
    at_head.kv_get_raw(db, key).map_err(|e| e.to_string())
}

/// One row and the part of it that is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowPart {
    pub db: DbId,
    pub key: Vec<u8>,
    /// How long the row must be.
    pub row_len: u64,
    /// The bytes of the row that are sent: `from..to`.
    pub from: u64,
    pub to: u64,
}

/// The body of a reply that is sent from rows.
#[derive(Clone)]
pub struct RowsBody {
    /// What `Content-Length` says: the bytes of `parts`, or of the body a
    /// `GET` would have had when the request is a `HEAD`.
    pub length: u64,
    /// Empty for a `HEAD`.
    pub parts: Vec<RowPart>,
    /// The database, for the thread that sends (`None`: a test's).
    pub db: Option<psinode_native::db::SharedDatabaseRef>,
}

impl std::fmt::Debug for RowsBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RowsBody")
            .field("length", &self.length)
            .field("parts", &self.parts)
            .finish()
    }
}
impl PartialEq for RowsBody {
    fn eq(&self, other: &RowsBody) -> bool {
        self.length == other.length && self.parts == other.parts
    }
}
impl Eq for RowsBody {}

impl RowsBody {
    /// The bytes of part `index` (`server.rs` calls it for each part in
    /// turn). `Err`: the row is not there or not as long as it must be.
    pub fn read_part(&self, index: usize, read: ReadRow<'_>) -> Result<Vec<u8>, String> {
        let part = &self.parts[index];
        let value = read(part.db, &part.key)?
            .ok_or_else(|| format!("row {} of the reply is not in the state", hex(&part.key)))?;
        if value.len() as u64 != part.row_len {
            return Err(format!(
                "row {} of the reply has {} bytes, not {}",
                hex(&part.key),
                value.len(),
                part.row_len
            ));
        }
        if part.from == 0 && part.to == part.row_len {
            return Ok(value);
        }
        Ok(value[part.from as usize..part.to as usize].to_vec())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What is to be sent for a reply that names rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// The reply as the service gave it, with this status, these headers
    /// set and no body: `304`, `416`.
    Bare {
        status: u16,
        set: Vec<(&'static str, String)>,
    },
    /// Status `200` or `206`, these headers set, and the rows.
    Rows {
        status: u16,
        set: Vec<(&'static str, String)>,
        length: u64,
        parts: Vec<RowPart>,
    },
}

/// One `Range` of bytes of a body of `size` bytes: `Ok(None)`: no range
/// this node answers (absent, another unit, several ranges, bad syntax):
/// the whole body. `Err(())`: a range that cannot be satisfied.
fn byte_range(header: Option<&[u8]>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(text) = header.and_then(|v| std::str::from_utf8(v).ok()) else {
        return Ok(None);
    };
    let Some(spec) = text.trim().strip_prefix("bytes=") else {
        return Ok(None);
    };
    let spec = spec.trim();
    if spec.contains(',') {
        return Ok(None);
    }
    let Some((first, last)) = spec.split_once('-') else {
        return Ok(None);
    };
    let (first, last) = (first.trim(), last.trim());
    let number = |text: &str| -> Option<u64> {
        (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse::<u64>().ok())
            .flatten()
    };
    if first.is_empty() {
        // the last n bytes
        let Some(n) = number(last) else {
            return Ok(None);
        };
        if n == 0 {
            return Err(());
        }
        return Ok(Some((size.saturating_sub(n), size - 1)));
    }
    let Some(first) = number(first) else {
        return Ok(None);
    };
    let last = if last.is_empty() {
        size - 1
    } else {
        match number(last) {
            Some(last) if last >= first => last.min(size - 1),
            _ => return Ok(None),
        }
    };
    if first >= size {
        return Err(());
    }
    Ok(Some((first, last)))
}

/// Whether an `If-None-Match` or `If-Range` value names `etag` (weak
/// comparison for the first, as RFC 9110 has it).
fn names_etag(header: &[u8], etag: &str, list: bool) -> bool {
    let Ok(text) = std::str::from_utf8(header) else {
        return false;
    };
    let strip = |tag: &str| {
        tag.trim()
            .strip_prefix("W/")
            .unwrap_or(tag.trim())
            .to_string()
    };
    if list {
        text.trim() == "*" || text.split(',').any(|tag| strip(tag) == strip(etag))
    } else {
        // If-Range: a strong comparison with one tag
        text.trim() == etag.trim() && !etag.trim().starts_with("W/")
    }
}

/// If `reply` names rows: takes the header and the record off it (its body
/// is then empty) and says what to send. `Ok(None)`: an ordinary reply.
/// `Err`: the reply is refused, with these words (a `500`).
pub fn plan(req: &Request, reply: &mut HttpReply) -> Result<Option<Plan>, String> {
    if !reply.headers.iter().any(|h| h.matches(SEND_ROWS_HEADER)) {
        return Ok(None);
    }
    reply.headers.retain(|h| !h.matches(SEND_ROWS_HEADER));
    if reply.status != 200 {
        return Err(format!(
            "a reply that names rows has status {}, not 200",
            reply.status
        ));
    }
    let record: HttpRows = psio::from_pssz(&std::mem::take(&mut reply.body))
        .map_err(|e| format!("a reply that names rows: its body is not an HttpRows: {e}"))?;
    let HttpRows {
        size,
        rowSize: row_size,
        rows,
    } = record;
    if row_size == 0 || row_size > MAX_ROW_SIZE {
        return Err(format!(
            "a reply that names rows: rowSize {row_size} is not in 1..={MAX_ROW_SIZE}"
        ));
    }
    if rows.len() > MAX_ROWS {
        return Err(format!(
            "a reply that names rows: {} rows, more than {MAX_ROWS}",
            rows.len()
        ));
    }
    if size == 0 || size.div_ceil(row_size) != rows.len() as u64 {
        return Err(format!(
            "a reply that names rows: {} rows for {size} bytes in rows of {row_size}",
            rows.len()
        ));
    }
    let mut dbs = Vec::with_capacity(rows.len());
    for row in &rows {
        dbs.push(match row.db {
            db if db == DbId::Service as u32 => DbId::Service,
            db if db == DbId::WriteOnly as u32 => DbId::WriteOnly,
            db => {
                return Err(format!(
                    "a reply that names rows: database {db} is not service or writeOnly"
                ))
            }
        });
    }
    let etag = reply
        .headers
        .iter()
        .find(|h| h.matches("ETag"))
        .map(|h| h.value.to_string());
    let conditional = req.method == "GET" || req.method == "HEAD";
    if let (true, Some(etag), Some(asked)) = (conditional, &etag, req.headers.get("if-none-match"))
    {
        if names_etag(asked, etag, true) {
            return Ok(Some(Plan::Bare {
                status: 304,
                set: Vec::new(),
            }));
        }
    }
    let mut set = vec![("Accept-Ranges", "bytes".to_string())];
    // A range is answered for a GET, and not when If-Range names another
    // version of the file.
    let ranged = req.method == "GET"
        && req.headers.get("if-range").is_none_or(|asked| {
            etag.as_deref()
                .is_some_and(|etag| names_etag(asked, etag, false))
        });
    let range = if ranged {
        match byte_range(req.headers.get("range"), size) {
            Ok(range) => range,
            Err(()) => {
                set.push(("Content-Range", format!("bytes */{size}")));
                return Ok(Some(Plan::Bare { status: 416, set }));
            }
        }
    } else {
        None
    };
    let (status, first, last) = match range {
        Some((first, last)) => {
            set.push(("Content-Range", format!("bytes {first}-{last}/{size}")));
            (206, first, last)
        }
        None => (200, 0, size - 1),
    };
    let length = last - first + 1;
    if req.method == "HEAD" {
        return Ok(Some(Plan::Rows {
            status,
            set,
            length,
            parts: Vec::new(),
        }));
    }
    let mut parts = Vec::new();
    let count = rows.len() as u64;
    for (index, (row, db)) in rows.into_iter().zip(dbs).enumerate() {
        let index = index as u64;
        let start = index * row_size;
        let row_len = if index + 1 == count {
            size - start
        } else {
            row_size
        };
        let end = start + row_len; // exclusive
        if end <= first || start > last {
            continue;
        }
        parts.push(RowPart {
            db,
            key: row.key,
            row_len,
            from: first.saturating_sub(start),
            to: (last + 1).min(end) - start,
        });
    }
    Ok(Some(Plan::Rows {
        status,
        set,
        length,
        parts,
    }))
}

/// Puts a plan's status and headers on the response made from the reply.
///
/// A reply that lets scripts of other origins read some of its headers
/// (`Access-Control-Expose-Headers`) lets them read the ones set here too:
/// a reader of ranges needs `Content-Range`.
pub fn apply(response: &mut Response, status: u16, set: &[(&'static str, String)]) {
    response.status = status;
    for (name, value) in set {
        response.headers.set(name, value.as_bytes());
    }
    const EXPOSE: &str = "Access-Control-Expose-Headers";
    if set.is_empty() || !response.headers.contains(EXPOSE) {
        return;
    }
    let mut exposed = response.headers.text(EXPOSE).trim().to_string();
    if exposed == "*" {
        return;
    }
    for (name, _) in set {
        if !exposed
            .split(',')
            .any(|token| token.trim().eq_ignore_ascii_case(name))
        {
            if !exposed.is_empty() {
                exposed.push_str(", ");
            }
            exposed.push_str(name);
        }
    }
    response.headers.set(EXPOSE, exposed.into_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Fields;
    use psibase::{HttpHeader, HttpRow};

    const MIB: u64 = 1_048_576;

    fn request(method: &str, headers: &[(&str, &str)]) -> Request {
        let mut fields = Fields::default();
        for (name, value) in headers {
            fields.set(name, value.as_bytes());
        }
        Request {
            method: method.to_string(),
            target: b"/file".to_vec(),
            version: 11,
            headers: fields,
            body: Vec::new(),
        }
    }

    /// A file of 2 MiB + 10 bytes in three rows, the second in writeOnly.
    fn reply() -> HttpReply {
        let rows = HttpRows {
            size: 2 * MIB + 10,
            rowSize: MIB,
            rows: vec![
                HttpRow {
                    db: DbId::Service as u32,
                    key: vec![1],
                },
                HttpRow {
                    db: DbId::WriteOnly as u32,
                    key: vec![2],
                },
                HttpRow {
                    db: DbId::Service as u32,
                    key: vec![3],
                },
            ],
        };
        HttpReply {
            status: 200,
            contentType: "video/mp4".into(),
            body: psio::to_pssz(&rows),
            headers: vec![
                HttpHeader::new("ETag", "\"abc\""),
                HttpHeader::new(SEND_ROWS_HEADER, "1"),
            ],
        }
    }

    fn planned(method: &str, headers: &[(&str, &str)]) -> Plan {
        let mut reply = reply();
        let plan = plan(&request(method, headers), &mut reply)
            .unwrap()
            .unwrap();
        assert!(reply.body.is_empty());
        assert!(!reply.headers.iter().any(|h| h.matches(SEND_ROWS_HEADER)));
        plan
    }

    fn spans(plan: &Plan) -> (u16, u64, Vec<(u8, u64, u64, u64)>) {
        match plan {
            Plan::Rows {
                status,
                length,
                parts,
                ..
            } => (
                *status,
                *length,
                parts
                    .iter()
                    .map(|p| (p.key[0], p.row_len, p.from, p.to))
                    .collect(),
            ),
            other => panic!("{other:?}"),
        }
    }

    fn header<'a>(plan: &'a Plan, name: &str) -> Option<&'a str> {
        let (Plan::Rows { set, .. } | Plan::Bare { set, .. }) = plan;
        set.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn an_ordinary_reply_is_left_alone() {
        let mut reply = HttpReply {
            status: 200,
            body: b"x".to_vec(),
            ..Default::default()
        };
        assert_eq!(plan(&request("GET", &[]), &mut reply), Ok(None));
        assert_eq!(reply.body, b"x");
    }

    #[test]
    fn the_whole_file() {
        let plan = planned("GET", &[]);
        assert_eq!(
            spans(&plan),
            (
                200,
                2 * MIB + 10,
                vec![(1, MIB, 0, MIB), (2, MIB, 0, MIB), (3, 10, 0, 10)]
            )
        );
        assert_eq!(header(&plan, "Accept-Ranges"), Some("bytes"));
        assert_eq!(header(&plan, "Content-Range"), None);
        match &plan {
            Plan::Rows { parts, .. } => {
                assert_eq!(parts[0].db, DbId::Service);
                assert_eq!(parts[1].db, DbId::WriteOnly);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn ranges() {
        let size = 2 * MIB + 10;
        // inside one row
        let plan = planned("GET", &[("Range", "bytes=5-9")]);
        assert_eq!(spans(&plan), (206, 5, vec![(1, MIB, 5, 10)]));
        assert_eq!(
            header(&plan, "Content-Range"),
            Some(format!("bytes 5-9/{size}").as_str())
        );
        // across a row's end
        let plan = planned("GET", &[("Range", &format!("bytes={}-{}", MIB - 1, MIB))]);
        assert_eq!(
            spans(&plan),
            (206, 2, vec![(1, MIB, MIB - 1, MIB), (2, MIB, 0, 1)])
        );
        // from a byte to the end
        let plan = planned("GET", &[("Range", &format!("bytes={}-", 2 * MIB))]);
        assert_eq!(spans(&plan), (206, 10, vec![(3, 10, 0, 10)]));
        // the last n bytes, and more than there are
        let plan = planned("GET", &[("Range", "bytes=-11")]);
        assert_eq!(
            spans(&plan),
            (206, 11, vec![(2, MIB, MIB - 1, MIB), (3, 10, 0, 10)])
        );
        assert_eq!(
            spans(&planned(
                "GET",
                &[("Range", &format!("bytes=-{}", size + 5))]
            ))
            .1,
            size
        );
        // an end past the file is the file's end
        let plan = planned(
            "GET",
            &[("Range", &format!("bytes={}-{}", 2 * MIB + 9, size + 100))],
        );
        assert_eq!(spans(&plan), (206, 1, vec![(3, 10, 9, 10)]));
        assert_eq!(
            header(&plan, "Content-Range"),
            Some(format!("bytes {}-{}/{size}", size - 1, size - 1).as_str())
        );
        // the first byte alone
        assert_eq!(
            spans(&planned("GET", &[("Range", "bytes=0-0")])),
            (206, 1, vec![(1, MIB, 0, 1)])
        );
    }

    #[test]
    fn a_range_that_is_not_answered_is_the_whole_file() {
        for range in [
            "bytes=0-1,5-6",
            "items=0-1",
            "bytes=9-5",
            "bytes=a-b",
            "bytes=",
            "bytes=-",
            "bytes=5",
        ] {
            assert_eq!(
                spans(&planned("GET", &[("Range", range)])).0,
                200,
                "{range}"
            );
        }
        // not for a POST
        assert_eq!(spans(&planned("POST", &[("Range", "bytes=0-1")])).0, 200);
    }

    #[test]
    fn a_range_outside_the_file() {
        let size = 2 * MIB + 10;
        for range in [
            format!("bytes={size}-"),
            format!("bytes={}-{}", size + 1, size + 2),
            "bytes=-0".to_string(),
        ] {
            let plan = planned("GET", &[("Range", &range)]);
            assert!(matches!(plan, Plan::Bare { status: 416, .. }), "{range}");
            assert_eq!(
                header(&plan, "Content-Range"),
                Some(format!("bytes */{size}").as_str())
            );
        }
    }

    #[test]
    fn if_none_match_and_if_range() {
        for asked in ["\"abc\"", "W/\"abc\"", "\"x\", \"abc\"", "*"] {
            assert!(
                matches!(
                    planned("GET", &[("If-None-Match", asked)]),
                    Plan::Bare { status: 304, .. }
                ),
                "{asked}"
            );
        }
        assert_eq!(
            spans(&planned("GET", &[("If-None-Match", "\"other\"")])).0,
            200
        );
        // If-Range with this version: the range; with another: the file
        assert_eq!(
            spans(&planned(
                "GET",
                &[("Range", "bytes=0-0"), ("If-Range", "\"abc\"")]
            ))
            .0,
            206
        );
        assert_eq!(
            spans(&planned(
                "GET",
                &[("Range", "bytes=0-0"), ("If-Range", "\"old\"")]
            ))
            .0,
            200
        );
        assert_eq!(
            spans(&planned(
                "GET",
                &[("Range", "bytes=0-0"), ("If-Range", "W/\"abc\"")]
            ))
            .0,
            200
        );
    }

    #[test]
    fn head_has_the_length_and_no_rows() {
        assert_eq!(spans(&planned("HEAD", &[])), (200, 2 * MIB + 10, vec![]));
        // a range is not answered for a HEAD
        assert_eq!(
            spans(&planned("HEAD", &[("Range", "bytes=0-0")])),
            (200, 2 * MIB + 10, vec![])
        );
    }

    #[test]
    fn refusals() {
        let refuse = |edit: &dyn Fn(&mut HttpRows, &mut HttpReply)| {
            let mut reply = reply();
            let mut rows: HttpRows = psio::from_pssz(&reply.body).unwrap();
            edit(&mut rows, &mut reply);
            if !reply.body.is_empty() {
                reply.body = psio::to_pssz(&rows);
            }
            plan(&request("GET", &[]), &mut reply).unwrap_err()
        };
        assert!(refuse(&|_, reply| reply.status = 404).contains("status 404"));
        assert!(refuse(&|_, reply| reply.body.clear()).contains("not an HttpRows"));
        assert!(refuse(&|rows, _| rows.rowSize = 0).contains("rowSize"));
        assert!(refuse(&|rows, _| rows.rowSize = MAX_ROW_SIZE + 1).contains("rowSize"));
        assert!(refuse(&|rows, _| rows.size = 0).contains("rows for 0 bytes"));
        assert!(refuse(&|rows, _| rows.size = 2 * MIB).contains("3 rows"));
        assert!(refuse(&|rows, _| rows.size = 3 * MIB + 1).contains("3 rows"));
        assert!(refuse(&|rows, _| rows.rows[1].db = DbId::Subjective as u32)
            .contains("is not service or writeOnly"));
        assert!(refuse(&|rows, _| rows.rows[1].db = DbId::Native as u32)
            .contains("is not service or writeOnly"));
        assert!(refuse(&|rows, _| {
            rows.rowSize = 1;
            rows.size = MAX_ROWS as u64 + 1;
            rows.rows = vec![HttpRow::default(); MAX_ROWS + 1];
        })
        .contains("more than"));
    }

    #[test]
    fn what_the_node_sets_is_exposed_where_the_reply_exposes() {
        let set = vec![
            ("Accept-Ranges", "bytes".to_string()),
            ("Content-Range", "bytes 0-0/9".to_string()),
        ];
        // no list: none is made
        let mut response = Response::new(200, 11);
        apply(&mut response, 206, &set);
        assert_eq!(response.status, 206);
        assert_eq!(response.headers.text("Content-Range"), "bytes 0-0/9");
        assert!(!response.headers.contains("Access-Control-Expose-Headers"));
        // a list: the two are added once, whatever their case there
        let mut response = Response::new(200, 11);
        response
            .headers
            .set("Access-Control-Expose-Headers", "ETag, content-range");
        apply(&mut response, 206, &set);
        assert_eq!(
            response.headers.text("Access-Control-Expose-Headers"),
            "ETag, content-range, Accept-Ranges"
        );
        // everything is exposed already
        let mut response = Response::new(200, 11);
        response.headers.set("Access-Control-Expose-Headers", "*");
        apply(&mut response, 206, &set);
        assert_eq!(response.headers.text("Access-Control-Expose-Headers"), "*");
        // a 304 sets nothing
        let mut response = Response::new(200, 11);
        response
            .headers
            .set("Access-Control-Expose-Headers", "ETag");
        apply(&mut response, 304, &[]);
        assert_eq!(
            response.headers.text("Access-Control-Expose-Headers"),
            "ETag"
        );
    }

    #[test]
    fn a_part_is_read_and_checked() {
        let read = |db: DbId, key: &[u8]| match (db, key) {
            (DbId::Service, [1]) => Ok(Some(vec![7; 100])),
            (DbId::Service, [2]) => Ok(Some(vec![7; 99])),
            _ => Ok(None),
        };
        let part = |key: u8, from, to| RowPart {
            db: DbId::Service,
            key: vec![key],
            row_len: 100,
            from,
            to,
        };
        let body = RowsBody {
            length: 0,
            parts: vec![
                part(1, 0, 100),
                part(1, 10, 15),
                part(2, 0, 100),
                part(3, 0, 100),
            ],
            db: None,
        };
        assert_eq!(body.read_part(0, &read).unwrap().len(), 100);
        assert_eq!(body.read_part(1, &read).unwrap(), vec![7; 5]);
        assert!(body
            .read_part(2, &read)
            .unwrap_err()
            .contains("has 99 bytes, not 100"));
        assert!(body
            .read_part(3, &read)
            .unwrap_err()
            .contains("is not in the state"));
    }
}
