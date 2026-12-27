//! The browser's table ABI. Keep the records in sync with Supervisor's table-wire.ts.
//! Plugins use opaque text cursors in the public Page API. Only the plugin
//! boundary interprets those cursors. Host and database cursors are keys.
use psibase_client_plugin::{
    host::api::args,
    page::{cursor_of, key_of, Connection, Edge, PageInfo},
};
use psio::{PsszPack, PsszUnpack};

#[derive(PsszPack)]
struct Range {
    table: String,
    page: Page,
}

#[derive(PsszPack)]
struct Page {
    first: Option<u32>,
    after: Option<Vec<u8>>,
    last: Option<u32>,
    before: Option<Vec<u8>>,
}

#[derive(PsszPack, PsszUnpack)]
struct Rows {
    edges: Vec<Row>,
    page_info: Info,
    block: u32,
}

#[derive(PsszPack, PsszUnpack)]
struct Row {
    node: Vec<u8>,
    cursor: Vec<u8>,
}

#[derive(PsszPack, PsszUnpack)]
struct Info {
    has_next_page: bool,
    has_previous_page: bool,
    start_cursor: Vec<u8>,
    end_cursor: Vec<u8>,
}

pub fn is_table(method: &str) -> bool {
    matches!(method, "table_get" | "table_range" | "table_apply")
}

pub fn request(method: &str, body: Vec<u8>) -> Option<Vec<u8>> {
    if method != "table_range" {
        return Some(body);
    }
    let args::table_range { table, page } = psio::from_pssz(&body).ok()?;
    page.size().ok()?;
    Some(psio::to_pssz(&Range {
        table,
        page: Page {
            first: page.first,
            last: page.last,
            after: page
                .after
                .as_deref()
                .filter(|cursor| !cursor.is_empty())
                .map(key_of)
                .transpose()
                .ok()?,
            before: page
                .before
                .as_deref()
                .filter(|cursor| !cursor.is_empty())
                .map(key_of)
                .transpose()
                .ok()?,
        },
    }))
}

pub fn reply(method: &str, body: Vec<u8>) -> Option<Vec<u8>> {
    if method != "table_range" {
        return Some(body);
    }
    let Rows {
        edges,
        page_info,
        block,
    } = psio::from_pssz(&body).ok()?;
    Some(psio::to_pssz(&Connection {
        edges: edges
            .into_iter()
            .map(|row| Edge {
                node: row.node,
                cursor: cursor_of(&row.cursor),
            })
            .collect(),
        page_info: PageInfo {
            has_next_page: page_info.has_next_page,
            has_previous_page: page_info.has_previous_page,
            start_cursor: cursor_of(&page_info.start_cursor),
            end_cursor: cursor_of(&page_info.end_cursor),
        },
        block,
    }))
}
