//! The service of the page-queries example: a table read by pages, whose
//! cursor is the row's key. One member of each kind a page must not read
//! through a JSON number or as text: a 64-bit integer, bytes, and a list
//! with a typed cursor.
//!
//! The doc comments here are the schema's descriptions: they are in
//! `../schema.graphql`, and become the comments of the types the page's
//! build generates.

use psio::graphql::Connection;
use psio::GraphqlObject;

/// The id of the first row: every id, and so every cursor, is beyond 2^53.
pub const FIRST_ROW: u64 = 1 << 60;
/// How many rows there are.
pub const ROWS: u64 = 5;

/// A row of the table.
#[derive(Clone, Debug, PartialEq, GraphqlObject)]
pub struct Row {
    /// The row's key, and its cursor: beyond 2^53.
    pub id: u64,
    pub name: String,
    /// The row's bytes; empty for the first.
    pub payload: Vec<u8>,
}

pub fn row(id: u64) -> Row {
    let n = id - FIRST_ROW;
    Row {
        id,
        name: format!("row {n}"),
        payload: (0..n * 3).map(|b| (b * 37 + 200) as u8).collect(),
    }
}

pub struct Query;

#[psio::graphql_object]
impl Query {
    /// The table, by pages. The cursor of a row is its id: a number, not
    /// text.
    ///
    /// - `first`: how many rows (2 unless said).
    /// - `after`: the cursor of the row before the first one wanted.
    pub fn rows(&self, first: Option<i32>, after: Option<u64>) -> Connection<Row, u64> {
        let start = after
            .map_or(FIRST_ROW, |cursor| cursor.saturating_add(1))
            .max(FIRST_ROW);
        let end = start
            .saturating_add(first.unwrap_or(2).clamp(0, 10) as u64)
            .min(FIRST_ROW + ROWS);
        Connection::new(
            (start..end.max(start)).map(|id| (id, row(id))),
            start > FIRST_ROW,
            end < FIRST_ROW + ROWS,
        )
    }
}
