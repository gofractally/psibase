use crate::{
    kv_greater_equal_bytes, kv_less_than_bytes, kv_max_bytes, BlockNum, BlockTime, EventDb,
    MethodNumber, RawKey, ServiceWrapper, TableIndex, TableRecord,
};
use async_graphql::connection::{query_with, Connection, Edge, EmptyFields};
use async_graphql::{ContainerType, OutputType, SimpleObject, TypeName};
use psio::key::KeyPack;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_aux::prelude::deserialize_number_from_string;
use serde_json::Value;
use std::borrow::Cow;
use std::cmp::{max, min};
use std::collections::HashMap;
use std::fmt::Write;
use std::mem::take;
use std::ops::RangeBounds;

/// GraphQL Pagination through TableIndex
///
/// This allows you to query a [TableIndex] using the
/// [GraphQL Pagination Spec](https://graphql.org/learn/pagination/).
///
/// [range](Self::range), [gt](Self::gt), [ge](Self::ge),
/// [lt](Self::lt), [le](Self::le), [gt_raw](Self::gt_raw),
/// [ge_raw](Self::ge_raw), [lt_raw](Self::lt_raw), and
/// [le_raw](Self::le_raw) define a range. The range initially
/// covers the entire index; each of these functions shrink it
/// (set intersection).
///
/// [first](Self::first), [last](Self::last), [before](Self::before),
/// and [after](Self::after) page through the range. They conform to
/// the Pagination Spec, except [query](Self::query) produces an
/// error if both `first` and `last` are Some.
pub struct TableQuery<Key: KeyPack, Record: TableRecord> {
    index: TableIndex<Key, Record>,
    first: Option<i32>,
    last: Option<i32>,
    before: Option<String>,
    after: Option<String>,
    begin: Option<RawKey>,
    end: Option<RawKey>,
}

impl<Key: KeyPack, Record: TableRecord> TableQuery<Key, Record> {
    /// Query a table's index
    pub fn new(table_index: TableIndex<Key, Record>) -> Self {
        Self {
            index: table_index,
            first: None,
            last: None,
            before: None,
            after: None,
            begin: None,
            end: None,
        }
    }

    /// Query a subindex of a table
    ///
    /// Holds the first field(s) of a key constant, while searching and
    /// iterating through the remaining fields of the key.
    ///
    /// Parameters:
    /// - Type argument `RemainingKey`: specifies the types of the
    /// remaining fields. If there's more than 1 remaining field, then use a tuple.
    /// - `table_index`: The table index to query.
    /// - `subkey`: Provides the key fields that remain constant. If there's more
    /// than 1 field, then use a tuple.
    pub fn subindex<RemainingKey: KeyPack>(
        table_index: TableIndex<Key, Record>,
        subkey: &impl KeyPack,
    ) -> TableQuery<RemainingKey, Record> {
        let mut prefix = table_index.prefix;
        prefix.extend_from_slice(&psio::to_key(&subkey));
        TableQuery {
            index: TableIndex::new(
                &table_index.db,
                prefix,
                table_index.is_secondary,
                table_index.own,
            ),
            first: None,
            last: None,
            before: None,
            after: None,
            begin: None,
            end: None,
        }
    }

    /// Limit the result to the first `n` (if Some) matching records.
    ///
    /// This replaces the current value.
    pub fn first(mut self, n: Option<i32>) -> Self {
        self.first = n;
        self
    }

    /// Limit the result to the last `n` (if Some) matching records.
    ///
    /// This replaces the current value.
    pub fn last(mut self, n: Option<i32>) -> Self {
        self.last = n;
        self
    }

    /// Resume paging. Limits the result to records before `cursor`
    /// (if Some). `cursor` is opaque; get it from a
    /// previously-returned
    /// [Connection](async_graphql::connection::Connection).
    ///
    /// This replaces the current value.
    pub fn before(mut self, cursor: Option<String>) -> Self {
        self.before = cursor;
        self
    }

    /// Resume paging. Limits the result to records after `cursor`
    /// (if Some). `cursor` is opaque; get it from a
    /// previously-returned
    /// [Connection](async_graphql::connection::Connection).
    ///
    /// This replaces the current value.
    pub fn after(mut self, cursor: Option<String>) -> Self {
        self.after = cursor;
        self
    }

    fn with_key<F: FnOnce(Self, RawKey) -> Self>(self, key: Option<&Key>, f: F) -> Self {
        if let Some(key) = key {
            let mut raw = self.index.prefix.clone();
            raw.extend_from_slice(&psio::to_key(key));
            f(self, RawKey::new(raw))
        } else {
            self
        }
    }

    /// Limit the result to records with keys greater than `key`.
    ///
    /// If `key` is Some then this intersects with the existing range.
    pub fn gt(self, key: Option<&Key>) -> Self {
        self.with_key(key, |this, k| this.gt_raw(k))
    }

    /// Limit the result to records with keys greater than or
    /// equal to `key`.
    ///
    /// If `key` is Some then this intersects with the existing range.
    pub fn ge(self, key: Option<&Key>) -> Self {
        self.with_key(key, |this, k| this.ge_raw(k))
    }

    /// Limit the result to records with keys less than `key`.
    ///
    /// If `key` is Some then this intersects with the existing range.
    pub fn lt(self, key: Option<&Key>) -> Self {
        self.with_key(key, |this, k| this.lt_raw(k))
    }

    /// Limit the result to records with keys less than or
    /// equal to `key`.
    ///
    /// If `key` is Some then this intersects with the existing range.
    pub fn le(self, key: Option<&Key>) -> Self {
        self.with_key(key, |this, k| this.le_raw(k))
    }

    /// Limit the result to records with keys within range.
    ///
    /// This intersects with the existing range.
    pub fn range(mut self, bounds: impl RangeBounds<Key>) -> Self {
        self = match bounds.start_bound() {
            std::ops::Bound::Included(b) => self.ge(Some(b)),
            std::ops::Bound::Excluded(b) => self.gt(Some(b)),
            std::ops::Bound::Unbounded => self,
        };
        match bounds.end_bound() {
            std::ops::Bound::Included(b) => self.le(Some(b)),
            std::ops::Bound::Excluded(b) => self.lt(Some(b)),
            std::ops::Bound::Unbounded => self,
        }
    }

    /// Limit the result to records with keys greater than `key`.
    ///
    /// This intersects with the existing range. `key` must include
    /// the index's prefix.
    pub fn gt_raw(self, mut key: RawKey) -> Self {
        key.data.push(0);
        self.ge_raw(key)
    }

    /// Limit the result to records with keys greater than or
    /// equal to `key`.
    ///
    /// This intersects with the existing range. `key` must include
    /// the index's prefix.
    pub fn ge_raw(mut self, key: RawKey) -> Self {
        if let Some(begin) = self.begin {
            self.begin = Some(max(begin, key));
        } else {
            self.begin = Some(key);
        }
        self
    }

    /// Limit the result to records with keys less than `key`.
    ///
    /// This intersects with the existing range. `key` must include
    /// the index's prefix.
    pub fn lt_raw(mut self, key: RawKey) -> Self {
        if let Some(end) = self.end {
            self.end = Some(min(end, key));
        } else {
            self.end = Some(key);
        }
        self
    }

    /// Limit the result to records with keys less than or
    /// equal to `key`.
    ///
    /// This intersects with the existing range. `key` must include
    /// the index's prefix.
    pub fn le_raw(self, mut key: RawKey) -> Self {
        key.data.push(0);
        self.lt_raw(key)
    }

    fn get_value_from_bytes(&self, bytes: Vec<u8>) -> Option<Record> {
        if self.index.is_secondary {
            crate::kv_get_bytes(&self.index.db, &bytes)
                .map(|row| crate::table::decode_row(self.index.own, &row))
        } else {
            Some(crate::table::decode_row(self.index.own, &bytes))
        }
    }

    // The range is the index's prefix and nothing else, whatever the
    // bounds say. A bound may come from a client (`before`, `after`): a
    // cursor is a raw key, and the node matches a found key against the
    // first bytes of the key it is GIVEN, so a bound from outside the
    // prefix moved the whole query into another sub-index, past whatever
    // the service checked before building the query
    // (gofractally/psibase#2403). So a bound is brought inside the prefix
    // before it is used, and a key that comes back is looked at again.

    fn next(&mut self) -> Option<(&[u8], Record)> {
        let prefix = &self.index.prefix[..];
        let key = match &self.begin {
            // Before the prefix's first key: from its start.
            Some(k) if k.data[..] > *prefix => &k.data[..],
            _ => prefix,
        };
        // After the prefix's last key: nothing.
        if !key.starts_with(prefix) {
            return None;
        }
        let value = kv_greater_equal_bytes(&self.index.db, key, prefix.len() as u32);

        if let Some((found, value)) = value {
            if !found.starts_with(&self.index.prefix) {
                return None;
            }
            self.begin = Some(RawKey::new(found));
            if self.end.is_some() && self.begin >= self.end {
                return None;
            }
            self.begin.as_mut().unwrap().data.push(0);
            let k = &self.begin.as_ref().unwrap().data;
            self.get_value_from_bytes(value)
                .map(|v| (&k[..k.len() - 1], v))
        } else {
            None
        }
    }

    fn next_back(&mut self) -> Option<(&[u8], Record)> {
        let prefix = &self.index.prefix[..];
        let value = match &self.end {
            // At or before the prefix's first key: nothing.
            Some(back_key) if back_key.data[..] <= *prefix => return None,
            Some(back_key) if back_key.data.starts_with(prefix) => {
                kv_less_than_bytes(&self.index.db, &back_key.data[..], prefix.len() as u32)
            }
            // After the prefix's last key, or no bound: from its end.
            _ => kv_max_bytes(&self.index.db, prefix),
        };

        if let Some((found, value)) = value {
            if !found.starts_with(&self.index.prefix) {
                return None;
            }
            self.end = Some(RawKey::new(found));
            if self.end <= self.begin {
                return None;
            }
            // The whole key: it is the row's cursor. (`next` cuts the
            // byte it added to step past the row; nothing is added here.)
            let k = &self.end.as_ref().unwrap().data;
            self.get_value_from_bytes(value).map(|v| (&k[..], v))
        } else {
            None
        }
    }

    /// One page of the range: its rows with their keys, in the index's
    /// order, and whether the range has rows before and after them.
    /// `after` and `before` are cursors already read as keys.
    fn page(
        mut self,
        after: Option<RawKey>,
        before: Option<RawKey>,
        first: Option<usize>,
        last: Option<usize>,
    ) -> (Vec<(Vec<u8>, Record)>, bool, bool) {
        let orig_begin = self.begin.clone();
        let orig_end = self.end.clone();
        if let Some(after) = after {
            self = self.gt_raw(after);
        }
        if let Some(before) = before {
            self = self.lt_raw(before);
        }

        let mut items = Vec::new();
        if let Some(n) = last {
            while items.len() < n {
                if let Some((k, v)) = self.next_back() {
                    items.push((k.to_owned(), v));
                } else {
                    break;
                }
            }
            items.reverse();
        } else {
            let n = first.unwrap_or(usize::MAX);
            while items.len() < n {
                if let Some((k, v)) = self.next() {
                    items.push((k.to_owned(), v));
                } else {
                    break;
                }
            }
        }

        let mut has_previous_page = false;
        let mut has_next_page = false;
        if let Some(item) = items.first() {
            if let Some((found, _)) =
                kv_less_than_bytes(&self.index.db, &item.0, self.index.prefix.len() as u32)
            {
                let found_key = RawKey::new(found);
                has_previous_page = orig_begin.is_none() || found_key >= orig_begin.unwrap();
            }
        }
        if let Some(item) = items.last() {
            let mut k = item.0.clone();
            k.push(0);
            if let Some((found, _)) =
                kv_greater_equal_bytes(&self.index.db, &k, self.index.prefix.len() as u32)
            {
                let found_key = RawKey::new(found);
                has_next_page = orig_end.is_none() || found_key < orig_end.unwrap();
            }
        }
        (items, has_previous_page, has_next_page)
    }

    /// The page as a connection of `psio::graphql`, for a service that
    /// answers pql ([serve_pql](crate::serve_pql)): the same rows, the
    /// same cursors (a row's key, in hex) and the same `pageInfo` as
    /// [query](Self::query) gives, and the same refusals: a negative
    /// `first` or `last`, a cursor that is not hex. (With both `first` and
    /// `last`, `last` is answered, there as here.)
    pub fn pql(mut self) -> Result<psio::graphql::Connection<Record>, String> {
        let (after, before, first, last) = pql_page_args(
            take(&mut self.after),
            take(&mut self.before),
            take(&mut self.first),
            take(&mut self.last),
            |cursor| {
                psio::from_hex(cursor)
                    .map(RawKey::new)
                    .map_err(|error| error.what.to_string())
            },
        )?;
        let (items, has_previous_page, has_next_page) = self.page(after, before, first, last);
        Ok(psio::graphql::Connection::new(
            items.into_iter().map(|(k, v)| (psio::to_hex(&k), v)),
            has_previous_page,
            has_next_page,
        ))
    }
}

/// The paging arguments of a connection as async-graphql's `query_with`
/// reads them, with its words for what it refuses, so that a field answers
/// the same whichever engine runs it.
fn pql_page_args<Cursor>(
    after: Option<String>,
    before: Option<String>,
    first: Option<i32>,
    last: Option<i32>,
    read: impl Fn(&str) -> Result<Cursor, String>,
) -> Result<(Option<Cursor>, Option<Cursor>, Option<usize>, Option<usize>), String> {
    let first = match first {
        Some(first) if first < 0 => {
            return Err("The \"first\" parameter must be a non-negative number".into())
        }
        Some(first) => Some(first as usize),
        None => None,
    };
    let last = match last {
        Some(last) if last < 0 => {
            return Err("The \"last\" parameter must be a non-negative number".into())
        }
        Some(last) => Some(last as usize),
        None => None,
    };
    let before = before.map(|before| read(&before)).transpose()?;
    let after = after.map(|after| read(&after)).transpose()?;
    Ok((after, before, first, last))
}

impl<Key: KeyPack, Record: TableRecord + OutputType> TableQuery<Key, Record> {
    pub async fn query(mut self) -> async_graphql::Result<Connection<RawKey, Record>> {
        query_with(
            take(&mut self.after),
            take(&mut self.before),
            take(&mut self.first),
            take(&mut self.last),
            |after: Option<RawKey>, before, first, last| async move {
                let (items, has_previous_page, has_next_page) =
                    self.page(after, before, first, last);
                let mut conn = Connection::new(has_previous_page, has_next_page);
                conn.edges
                    .extend(items.into_iter().map(|(k, v)| Edge::new(RawKey::new(k), v)));
                Ok::<_, &'static str>(conn)
            },
        )
        .await
    }
}

pub trait NamedEvent {
    fn name() -> MethodNumber;
}

pub trait GetEventDb {
    fn db() -> EventDb;
}

#[derive(Debug)]
struct SqlRow {
    rowid: u64,
    data: Value,
}

impl<'de> Deserialize<'de> for SqlRow {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let mut map: serde_json::Map<String, Value> = serde_json::Map::deserialize(deserializer)?;

        let rowid = map
            .remove("rowid")
            // A 64-bit integer in I-JSON: bare up to 2^53 - 1, a decimal
            // string beyond (the legacy writer always wrote a string).
            .and_then(|v| match v {
                Value::String(s) => s.parse::<u64>().ok(),
                Value::Number(n) => n.as_u64(),
                _ => None,
            })
            .ok_or_else(|| serde::de::Error::missing_field("rowid"))?;

        let data = Value::Object(map);

        Ok(SqlRow { rowid, data })
    }
}
/// Block context for an event row
#[derive(SimpleObject, psio::GraphqlObject, Default, Clone)]
pub struct EventBlockInfo {
    pub block_num: Option<BlockNum>,
    pub block_time: Option<BlockTime>,
}

// An event row with injected block context
struct SqlRowWithBlockContext {
    rowid: u64,
    block: EventBlockInfo,
    data: Value,
}

/// GraphQL object that adds block context (`block`) to a typed event payload.
///
/// `T`'s fields are flattened alongside `block`. `T` must not have a field named
/// `block`.
#[derive(SimpleObject)]
#[graphql(name_type)]
pub struct WithBlockContext<T: OutputType + ContainerType> {
    pub block: EventBlockInfo,
    #[graphql(flatten)]
    pub data: T,
}

impl<T: OutputType + ContainerType> TypeName for WithBlockContext<T> {
    fn type_name() -> Cow<'static, str> {
        format!("{}WithBlockContext", T::type_name()).into()
    }
}

/// Event history connection: each edge `node` is a [`WithBlockContext<T>`] (includes block context).
pub type EventConnection<T> = Connection<u64, WithBlockContext<T>, EmptyFields, EmptyFields>;

/// The same two types for a service that answers pql
/// ([serve_pql](crate::serve_pql)) and has no async-graphql in it: an
/// event's payload with its block, and a page of such events. They have
/// the names and fields of the two above (`<T>WithBlockContext`,
/// `<T>WithBlockContextConnection`); [EventQuery::pql] builds one.
pub mod pql {
    use super::EventBlockInfo;

    /// `T`'s fields beside `block`.
    // `T` must not have a field named `block`.
    #[derive(psio::GraphqlObject, Clone)]
    pub struct WithBlockContext<T> {
        pub block: EventBlockInfo,
        #[graphql(flatten)]
        pub data: T,
    }

    /// A page of stored events; a cursor is the event's row number.
    pub type EventConnection<T> = psio::graphql::Connection<WithBlockContext<T>>;
}

#[derive(Deserialize)]
struct RowBlockStartRow {
    #[serde(
        rename = "rowIndex",
        deserialize_with = "deserialize_number_from_string"
    )]
    row_index: usize,
    #[serde(
        rename = "blockNum",
        deserialize_with = "deserialize_number_from_string"
    )]
    block_num: BlockNum,
    #[serde(
        rename = "blockTime",
        deserialize_with = "deserialize_number_from_string"
    )]
    block_time: BlockTime,
}

/// Fetches block metadata for each event rowid.
fn fetch_block_start_rows(
    rows: impl IntoIterator<Item = (usize, u64)>,
) -> Result<Vec<RowBlockStartRow>, String> {
    let mut values = String::new();
    for (i, rowid) in rows {
        if !values.is_empty() {
            values.push_str(", ");
        }
        let _ = write!(values, "({}, {})", i, rowid);
    }
    if values.is_empty() {
        return Ok(Vec::new());
    }

    let sql = format!(
        "WITH rows(rowIndex, rowId) AS (VALUES {}) \
        SELECT r.rowIndex, m.blockNum, m.blockTime \
        FROM rows r \
        JOIN \"history.transact.blockStart\" m ON m.ROWID = ( \
            SELECT ROWID \
            FROM \"history.transact.blockStart\" \
            WHERE ROWID <= r.rowId \
            ORDER BY ROWID DESC \
            LIMIT 1 \
        )",
        values
    );

    let json = crate::services::r_events::Wrapper::call().sqlQuery(sql, vec![]);
    serde_json::from_slice(&json)
        .map_err(|e| format!("Failed to deserialize row block starts: {}", e))
}

fn fetch_block_context(
    rows: impl IntoIterator<Item = (usize, u64)>,
) -> Result<HashMap<usize, EventBlockInfo>, String> {
    let mut result = HashMap::new();
    for block_start in fetch_block_start_rows(rows)? {
        result.insert(
            block_start.row_index,
            EventBlockInfo {
                block_num: Some(block_start.block_num),
                block_time: Some(block_start.block_time),
            },
        );
    }

    Ok(result)
}

fn add_block_context(rows: Vec<SqlRow>) -> Result<Vec<SqlRowWithBlockContext>, String> {
    let mut block_info = fetch_block_context(rows.iter().enumerate().map(|(i, r)| (i, r.rowid)))?;

    let mut events = Vec::with_capacity(rows.len());
    for (i, row) in rows.into_iter().enumerate() {
        let block = block_info.remove(&i).unwrap_or_default();
        events.push(SqlRowWithBlockContext {
            rowid: row.rowid,
            block,
            data: row.data,
        });
    }

    Ok(events)
}

/// GraphQL Pagination through Event tables
///
/// Event tables are stored in an SQLite database in a service.
///
/// This interface allows you to query the event tables using the
/// [GraphQL Pagination Spec](https://relay.dev/graphql/connections.htm).
///
/// [condition](Self::condition) defines a SQL WHERE clause filter.
/// [first](Self::first), [last](Self::last), [before](Self::before),
/// and [after](Self::after) page through the results.
///
/// They conform to the Pagination Spec, except that simultaneous `first`
/// and `last` arguments are forbidden, rather than simply discouraged.
pub struct EventQuery<T: DeserializeOwned> {
    table_name: String,
    condition: Option<String>,
    params: Vec<String>,
    first: Option<i32>,
    last: Option<i32>,
    before: Option<String>,
    after: Option<String>,
    debug: bool,
    _phantom: std::marker::PhantomData<T>,
}

impl<T: DeserializeOwned> EventQuery<T> {
    /// Create a new query for the given table
    pub fn new(table_name: impl Into<String>) -> Self {
        Self {
            table_name: format!("\"{}\"", table_name.into()),
            condition: None,
            params: Vec::new(),
            first: None,
            last: None,
            before: None,
            after: None,
            debug: false,
            _phantom: std::marker::PhantomData,
        }
    }

    /// Enable debug output printing
    pub fn with_debug_output(mut self) -> Self {
        self.debug = true;
        self
    }

    /// Add a SQL WHERE clause condition to filter results
    ///
    /// This replaces the current condition if one exists.
    pub fn condition(mut self, condition: impl Into<String>) -> Self {
        self.condition = Some(condition.into());
        self.params.clear();
        self
    }

    /// Add a SQL WHERE clause condition with parameters to filter results
    ///
    /// This replaces the current condition and parameters if they exist.
    ///
    /// Parameters are bound using `sqlite3_bind_text` and are safe from SQL injection.
    /// Use `?` placeholders in the condition string, and provide corresponding parameter
    /// values in the `params` vector. Parameters are bound in order.
    ///
    /// For LIKE patterns, include wildcards (e.g., `%`) in the parameter values, not in the SQL.
    pub fn condition_with_params(
        mut self,
        condition: impl Into<String>,
        params: Vec<String>,
    ) -> Self {
        self.condition = Some(condition.into());
        self.params = params;
        self
    }

    /// Limit the result to the first `n` (if Some) matching records.
    ///
    /// This replaces the current value. Returns error if n is negative.
    pub fn first(mut self, first: Option<i32>) -> Self {
        if let Some(n) = first {
            if n < 0 || n == i32::MAX {
                crate::abort_message("'first' value out of range");
            }
            if self.last.is_some() {
                crate::abort_message("Cannot specify both 'first' and 'last'");
            }
        }

        self.first = first;
        self
    }

    /// Limit the result to the last `n` (if Some) matching records.
    ///
    /// This replaces the current value. Returns error if n is negative.
    pub fn last(mut self, last: Option<i32>) -> Self {
        if let Some(n) = last {
            if n < 0 || n == i32::MAX {
                crate::abort_message("'last' value out of range");
            }
            if self.first.is_some() {
                crate::abort_message("Cannot specify both 'first' and 'last'");
            }
        }

        self.last = last;
        self
    }

    /// Resume paging. Limits the result to records before `cursor`
    /// (if Some). `cursor` is opaque; get it from a
    /// previously-returned
    /// [Connection](async_graphql::connection::Connection).
    ///
    /// This replaces the current value.
    pub fn before(mut self, before: Option<String>) -> Self {
        self.before = before;
        self
    }

    /// Resume paging. Limits the result to records after `cursor`
    /// (if Some). `cursor` is opaque; get it from a
    /// previously-returned
    /// [Connection](async_graphql::connection::Connection).
    ///
    /// This replaces the current value.
    pub fn after(mut self, after: Option<String>) -> Self {
        self.after = after;
        self
    }

    fn generate_sql_query(
        &self,
        limit: Option<i32>,
        descending: bool,
        before: Option<String>,
        after: Option<String>,
    ) -> String {
        let mut filters = vec![];
        if let Some(cond) = &self.condition {
            if !cond.trim().is_empty() {
                filters.push(cond.clone());
            }
        }
        if let Some(b) = before.and_then(|s| s.parse::<u64>().ok()) {
            filters.push(format!("ROWID < {}", b));
        }
        if let Some(a) = after.and_then(|s| s.parse::<u64>().ok()) {
            filters.push(format!("ROWID > {}", a));
        }

        let order = if descending { "DESC" } else { "ASC" };
        let mut query = format!("SELECT ROWID, * FROM {}", self.table_name);

        if !filters.is_empty() {
            query.push_str(" WHERE ");
            query.push_str(&filters.join(" AND "));
        }

        query.push_str(&format!(" ORDER BY ROWID {order}"));

        if let Some(l) = limit {
            query.push_str(&format!(" LIMIT {l}"));
        }

        query
    }

    fn sql_query(&self, query: String, params: Vec<String>) -> String {
        if self.debug {
            crate::write_console(&format!("[EventQuery] SQL query str: {}\n", query));
            crate::write_console(&format!("[EventQuery] SQL params: {:?}\n", params));
        }

        let json = crate::services::r_events::Wrapper::call()
            .sqlQuery(query, params.into_iter().map(Into::into).collect());
        let json_str = String::from_utf8(json).expect("r-events answers with JSON text");

        if self.debug {
            crate::write_console(&format!("[EventQuery] Raw JSON response: {}\n", json_str));
        }

        json_str
    }

    fn all_edges(&self) -> (Vec<SqlRow>, bool, bool) {
        let mut limit_plus_one: Option<i32> = None;
        let mut descending: bool = false;

        if let Some(n) = self.first {
            limit_plus_one = Some(n + 1);
        } else if let Some(n) = self.last {
            limit_plus_one = Some(n + 1);
            descending = true;
        }

        let query = self.generate_sql_query(
            limit_plus_one,
            descending,
            self.before.clone(),
            self.after.clone(),
        );

        let json_str = self.sql_query(query, self.params.clone());
        let mut rows: Vec<SqlRow> = serde_json::from_str(&json_str).unwrap_or_else(|e| {
            if self.debug {
                crate::write_console(&format!("[EventQuery] Failed to deserialize rows: {}\n", e));
            }
            crate::abort_message(&format!("Failed to deserialize rows: {}", e))
        });

        let mut has_next_page = false;
        let mut has_previous_page = false;
        let mut user_limit: Option<i32> = None;

        if let Some(n) = self.first {
            has_next_page = rows.len() > n as usize;
            user_limit = Some(n);
        } else if let Some(n) = self.last {
            has_previous_page = rows.len() > n as usize;
            user_limit = Some(n);
        }

        if let Some(user_limit) = user_limit {
            if rows.len() > user_limit as usize {
                rows.truncate(user_limit as usize);
            }
        }

        if self.last.is_some() {
            rows.reverse();
        }

        (rows, has_previous_page, has_next_page)
    }

    /// Execute the query and return the page as a connection of
    /// `psio::graphql`, for a service that answers pql
    /// ([serve_pql](crate::serve_pql)): the same SQL, rows, cursors (an
    /// event's row number, in digits) and `pageInfo` as
    /// [query](Self::query), and the same refusals.
    pub fn pql(&self) -> Result<pql::EventConnection<T>, String> {
        let (rows, has_previous_page, has_next_page) = self.all_edges();
        let rows = add_block_context(rows)?;
        let mut edges = Vec::with_capacity(rows.len());
        for row in rows {
            let data = serde_json::from_value(row.data)
                .map_err(|e| format!("Failed to deserialize row {}: {}", row.rowid, e))?;
            edges.push((
                row.rowid.to_string(),
                pql::WithBlockContext {
                    block: row.block,
                    data,
                },
            ));
        }
        Ok(psio::graphql::Connection::new(
            edges,
            has_previous_page,
            has_next_page,
        ))
    }
}

impl<T: DeserializeOwned + OutputType + ContainerType> EventQuery<T> {
    /// Execute the query and return an EventConnection containing the results
    ///
    /// Returns error if both first and last are specified.
    pub fn query(&self) -> async_graphql::Result<EventConnection<T>> {
        let (rows, has_previous_page, has_next_page) = self.all_edges();
        let rows = add_block_context(rows)?;

        let mut connection: EventConnection<T> = Connection::new(has_previous_page, has_next_page);
        for row in rows {
            let data = serde_json::from_value(row.data).map_err(|e| {
                async_graphql::Error::new(format!("Failed to deserialize row {}: {}", row.rowid, e))
            })?;
            connection.edges.push(Edge::new(
                row.rowid,
                WithBlockContext {
                    block: row.block,
                    data,
                },
            ));
        }

        Ok(connection)
    }
}

#[cfg(test)]
mod pql_tests {
    use super::*;

    fn hex(cursor: &str) -> Result<Vec<u8>, String> {
        psio::from_hex(cursor).map_err(|error| error.what.to_string())
    }

    #[test]
    fn paging_arguments_are_read_as_async_graphql_reads_them() {
        assert_eq!(
            pql_page_args(None, None, None, None, hex),
            Ok((None, None, None, None))
        );
        assert_eq!(
            pql_page_args(Some("0a".into()), Some("ff01".into()), Some(3), None, hex),
            Ok((Some(vec![0x0a]), Some(vec![0xff, 1]), Some(3), None))
        );
        assert_eq!(
            pql_page_args(None, None, Some(-1), None, hex),
            Err("The \"first\" parameter must be a non-negative number".to_string())
        );
        assert_eq!(
            pql_page_args(None, None, None, Some(-1), hex),
            Err("The \"last\" parameter must be a non-negative number".to_string())
        );
        // A cursor that is not a key is refused, not taken for the start.
        assert!(pql_page_args(Some("nope".into()), None, None, None, hex).is_err());
        assert!(pql_page_args(None, Some("0".into()), None, None, hex).is_err());
    }

    #[derive(psio::GraphqlObject, serde::Deserialize, Clone)]
    struct Moved {
        token_id: u32,
        by: crate::AccountNumber,
    }

    struct Root;
    #[psio::graphql_object]
    impl Root {
        fn moves(&self, first: Option<i32>) -> Result<pql::EventConnection<Moved>, String> {
            let rows = (0..first.unwrap_or(2) as u32).map(|n| {
                (
                    (n + 7).to_string(),
                    pql::WithBlockContext {
                        block: EventBlockInfo {
                            block_num: Some(n + 100),
                            block_time: None,
                        },
                        data: Moved {
                            token_id: n,
                            by: crate::AccountNumber::from_exact("alice").unwrap(),
                        },
                    },
                )
            });
            Ok(psio::graphql::Connection::new(rows, false, true))
        }
    }

    /// A page of events has the names and the shape the async-graphql
    /// types give it: `<T>WithBlockContext` with `block` beside the
    /// event's own fields, in a connection whose cursors are row numbers.
    #[test]
    fn an_event_page_has_the_shape_of_the_text_engines() {
        let schema = psio::graphql::schema_of::<Root>().unwrap();
        let sdl = psio::graphql::to_sdl(&schema);
        for name in [
            "type MovedWithBlockContext",
            "type MovedWithBlockContextConnection",
            "type MovedWithBlockContextEdge",
            "type EventBlockInfo",
            "blockNum: Int",
            "tokenId: Int!",
            "by: AccountNumber!",
        ] {
            assert!(sdl.contains(name), "{name}: {sdl}");
        }
        let handlers = crate::schema_handlers();
        let answer = psio::graphql::run(
            &Root,
            &schema,
            "{ moves(first: 2) { edges { cursor node { block { blockNum blockTime } tokenId by } } pageInfo { hasNextPage hasPreviousPage startCursor endCursor } } }",
            &psio::graphql::Variables::new(),
            Some(&handlers),
        );
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(
            answer,
            serde_json::json!({ "data": { "moves": {
                "edges": [
                    { "cursor": "7", "node": { "block": { "blockNum": 100, "blockTime": null }, "tokenId": 0, "by": "alice" } },
                    { "cursor": "8", "node": { "block": { "blockNum": 101, "blockTime": null }, "tokenId": 1, "by": "alice" } },
                ],
                "pageInfo": { "hasNextPage": true, "hasPreviousPage": false, "startCursor": "7", "endCursor": "8" },
            } } })
        );
    }
}
