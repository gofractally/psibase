//! The browser's table ABI. Keep the records in sync with Supervisor's table-wire.ts.
use psibase_client_plugin::{
    host::api::args,
    page::{
        cursor_of, key_of, Connection, Edge, Page, PageInfo, PagePsszAccessors, ScanConnection,
        ScanConnectionPsszAccessors, ScanEdgePsszAccessors, ScanPage, ScanPageInfoPsszAccessors,
        ScanPagePsszAccessors, MAX_PAGE,
    },
};
use psio::{validate_pssz, PsszView};

pub fn is_table(method: &str) -> bool {
    matches!(
        method,
        "table_get" | "table_scan" | "table_range" | "table_apply"
    )
}

pub fn request(method: &str, body: Vec<u8>) -> Option<Vec<u8>> {
    match method {
        "table_get" => validate_pssz::<args::table_get>(&body).ok()?,
        "table_apply" => validate_pssz::<args::table_apply>(&body).ok()?,
        "table_scan" => {
            let page = PsszView::<(String, ScanPage)>::new(&body)
                .ok()?
                .field::<1>();
            if page.first().get().is_some() == page.last().get().is_some() {
                return None;
            }
        }
        "table_range" => {
            let args = PsszView::<(String, Page)>::new(&body).ok()?;
            let page = args.field::<1>();
            let key = |cursor: PsszView<Option<String>>| {
                cursor
                    .get()
                    .map(|value| value.view())
                    .transpose()
                    .ok()?
                    .filter(|text| !text.is_empty())
                    .map(key_of)
                    .transpose()
                    .ok()
            };
            let binary = ScanPage {
                first: page.first().get().map(|n| n.get()),
                last: page.last().get().map(|n| n.get()),
                after: key(page.after())?,
                before: key(page.before())?,
            };
            binary.size().ok()?;
            return psio::try_to_pssz(&(args.field::<0>().view().ok()?, binary)).ok();
        }
        _ => return None,
    }
    Some(body)
}

pub fn reply(method: &str, body: Vec<u8>) -> Option<Vec<u8>> {
    match method {
        "table_get" => validate_pssz::<Option<Vec<u8>>>(&body).ok()?,
        "table_apply" => validate_pssz::<bool>(&body).ok()?,
        "table_scan" | "table_range" => {
            let rows = PsszView::<ScanConnection>::new(&body).ok()?;
            if rows.edges().len() > MAX_PAGE as usize {
                return None;
            }
            if method == "table_range" {
                let info = rows.page_info();
                return psio::try_to_pssz(&Connection {
                    edges: rows
                        .edges()
                        .iter()
                        .map(|row| Edge {
                            node: row.node().bytes(),
                            cursor: cursor_of(row.cursor().bytes()),
                        })
                        .collect(),
                    page_info: PageInfo {
                        has_next_page: info.has_next_page().get(),
                        has_previous_page: info.has_previous_page().get(),
                        start_cursor: cursor_of(info.start_cursor().bytes()),
                        end_cursor: cursor_of(info.end_cursor().bytes()),
                    },
                    block: rows.block().get(),
                })
                .ok();
            }
        }
        _ => return None,
    }
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binary_table_operations_cannot_forward_invalid_frames() {
        for method in ["table_get", "table_scan", "table_apply", "table_range"] {
            assert!(is_table(method));
            assert!(request(method, vec![0xff]).is_none(), "{method}");
            assert!(reply(method, vec![0xff]).is_none(), "{method}");
        }
        assert!(!is_table("table_drop"));
        assert!(request("table_drop", vec![]).is_none());
        assert!(reply("table_drop", vec![]).is_none());
    }

    fn binary_rows() -> ScanConnection {
        use psibase_client_plugin::page::{ScanEdge, ScanPageInfo};
        ScanConnection {
            edges: vec![
                ScanEdge {
                    node: vec![],
                    cursor: vec![],
                },
                ScanEdge {
                    node: vec![0xff; 300_000],
                    cursor: vec![0, 0x80, 0xff],
                },
            ],
            page_info: ScanPageInfo {
                has_next_page: true,
                end_cursor: vec![0, 0x80, 0xff],
                ..Default::default()
            },
            block: 9,
        }
    }

    #[test]
    fn binary_table_requests_and_replies_retain_the_input_allocation() {
        let scan = args::table_scan {
            table: "t".into(),
            page: ScanPage {
                after: Some(vec![]),
                before: Some(vec![0, 0x80, 0xff]),
                ..ScanPage::first(50)
            },
        };
        for (method, args, answer) in [
            (
                "table_scan",
                psio::to_pssz(&scan),
                psio::to_pssz(&binary_rows()),
            ),
            (
                "table_get",
                psio::to_pssz(&args::table_get {
                    table: "t".into(),
                    key: vec![0, 0xff],
                }),
                psio::to_pssz(&Some(vec![255u8; 200_000])),
            ),
            (
                "table_apply",
                psio::to_pssz(&args::table_apply {
                    writes: vec![psibase_client_plugin::store::Write {
                        table: "t".into(),
                        key: vec![0],
                        value: Some(vec![0xbc; 200_000]),
                        ..Default::default()
                    }],
                }),
                psio::to_pssz(&true),
            ),
        ] {
            assert!(is_table(method));
            for (bytes, route) in [
                (args, request as fn(&str, Vec<u8>) -> Option<Vec<u8>>),
                (answer, reply),
            ] {
                let (p, snapshot) = (bytes.as_ptr(), bytes.clone());
                let routed = route(method, bytes).unwrap();
                assert_eq!(routed.as_ptr(), p);
                assert_eq!(routed, snapshot);
            }
        }
    }

    #[test]
    fn limits_and_page_direction_survive_the_binary_path() {
        for page in [
            ScanPage::default(),
            ScanPage {
                first: Some(1),
                ..ScanPage::last(2)
            },
        ] {
            let call = args::table_scan {
                table: "T".into(),
                page,
            };
            assert!(request("table_scan", psio::to_pssz(&call)).is_none());
        }
        let mut too_many = ScanConnection::default();
        too_many
            .edges
            .resize_with(MAX_PAGE as usize + 1, Default::default);
        assert!(reply("table_scan", psio::to_pssz(&too_many)).is_none());
        assert!(reply("table_range", psio::to_pssz(&too_many)).is_none());
    }

    #[test]
    fn installed_plugin_cursors_are_translated_without_reinterpreting_row_bytes() {
        let old = args::table_range {
            table: "t".into(),
            page: Page {
                after: Some(String::new()),
                before: Some("0080ff".into()),
                ..Page::first(5)
            },
        };
        let called = request("table_range", psio::to_pssz(&old)).unwrap();
        let binary = psio::from_pssz::<args::table_scan>(&called).unwrap();
        assert_eq!(binary.table, old.table);
        assert_eq!(binary.page, ScanPage::try_from(&old.page).unwrap());
        let rows = binary_rows();
        let response = reply("table_range", psio::to_pssz(&rows)).unwrap();
        let old = psio::from_pssz::<Connection<Vec<u8>>>(&response).unwrap();
        assert_eq!(old.block, rows.block);
        assert!(old.page_info.has_next_page);
        assert_eq!(old.page_info.end_cursor, "0080ff");
        assert_eq!(old.edges.len(), rows.edges.len());
        for (old, new) in old.edges.iter().zip(&rows.edges) {
            assert_eq!(old.node, new.node);
            assert_eq!(old.cursor, cursor_of(&new.cursor));
        }
    }
}
