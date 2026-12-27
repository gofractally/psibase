use psibase_client_plugin::envelope::{HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::live::{self, Live, LivePsszAccessors};
use psibase_client_plugin::page::{ScanConnection, ScanEdge, ScanPageInfoPsszAccessors};
use psibase_client_plugin::rt::{self, testing};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::Streaming;
use psibase_client_plugin::{
    table, Envelope, Incoming, LocalFuture, Page, Remote, Result, ScanPage, Table,
};
use psio::{from_pssz, to_pssz, PsszPack, PsszUnpack, PsszView};
use std::future::Future;
use std::ops::Range;
use std::task::{Context, Poll, Waker};

#[derive(Debug, PartialEq, PsszPack, PsszUnpack, PsszView)]
struct Item {
    id: u32,
    data: Vec<u8>,
}
table!(Item, persistent, u32, |r| r.id);

fn unexpected(_: Incoming) -> LocalFuture<Result<Vec<u8>>> {
    panic!("a reply is never dispatched as a request")
}

fn exchange<F: Future>(
    call: F,
    method: &str,
    answer: impl FnOnce(&[u8]) -> Vec<u8>,
) -> (F::Output, Range<usize>) {
    let mut call = std::pin::pin!(call);
    let mut cx = Context::from_waker(Waker::noop());
    assert!(call.as_mut().poll(&mut cx).is_pending());
    let [request]: [Envelope; 1] = testing::sent().try_into().unwrap();
    assert_eq!(request.method, method);
    assert_eq!(request.to, HOST);
    let allocation = deliver(&request, OK, answer(&request.body));
    let Poll::Ready(result) = call.as_mut().poll(&mut cx) else {
        panic!("missing reply")
    };
    (result, allocation)
}

fn deliver(request: &Envelope, method: &str, body: Vec<u8>) -> Range<usize> {
    let frame = to_pssz(&Envelope {
        in_reply_to: Some(request.request),
        from: request.to.clone(),
        method: method.into(),
        body,
        origin: Some("test".into()),
        ..Envelope::default()
    });
    let ptr = rt::alloc(frame.len());
    let allocation = ptr as usize..ptr as usize + frame.len();
    // SAFETY: alloc reserved exactly the space copied, then deliver_raw owns it.
    unsafe {
        std::ptr::copy_nonoverlapping(frame.as_ptr(), ptr, frame.len());
        rt::deliver_raw(ptr, frame.len(), unexpected);
    }
    allocation
}

fn inside(bytes: &[u8], frame: &Range<usize>) {
    let start = bytes.as_ptr() as usize;
    assert!(start > frame.start && start + bytes.len() <= frame.end);
}

#[test]
fn a_row_borrows_the_received_frame_across_other_calls() {
    testing::reset();
    let item = Item {
        id: 42,
        data: vec![0xa5; 65536],
    };
    let table = Table::<Item>::new();
    let (row, frame) = exchange(table.read(&42), "table_get", |body| {
        let args = PsszView::<(String, Vec<u8>)>::new(body).unwrap();
        assert_eq!(args.field::<0>().view().unwrap(), "Item");
        assert_eq!(args.field::<1>().bytes(), psio::to_key(&42u32));
        to_pssz(&Some(to_pssz(&item)))
    });
    let row = row.unwrap().unwrap();
    inside(row.bytes(), &frame);
    inside(row.view().data().bytes(), &frame);
    assert_eq!(row.view().id().get(), 42);
    let (owned, _) = exchange(table.get(&42), "table_get", |_| {
        to_pssz(&Some(to_pssz(&item)))
    });
    assert_eq!(owned.unwrap().unwrap(), item);
    assert_eq!(row.view().data().bytes(), item.data);
    let (missing, _) = exchange(table.read(&42), "table_get", |_| to_pssz(&None::<Vec<u8>>));
    assert!(missing.unwrap().is_none());
    let (invalid, _) = exchange(table.read(&42), "table_get", |_| {
        to_pssz(&Some(Vec::<u8>::new()))
    });
    assert!(invalid.is_err());
}

fn sample() -> Store {
    let mut store = Store::default();
    let table = store.tables.entry("Item".to_owned()).or_default();
    for id in 0..5 {
        table.insert(
            vec![0, 255, id as u8],
            to_pssz(&Item {
                id,
                data: vec![id as u8; 1024],
            }),
        );
    }
    store
}

#[test]
fn one_frame_for_all_rows_binary_cursors_and_page_info() {
    testing::reset();
    let store = sample();
    let table = Table::<Item>::new();
    let query = ScanPage {
        after: Some(vec![0, 255, 0]),
        before: Some(vec![0, 255, 4]),
        ..ScanPage::first(2)
    };
    let (page, frame) = exchange(table.scan_bytes(query.clone()), "table_scan", |body| {
        let args: args::table_scan = from_pssz(body).unwrap();
        assert_eq!(args.page, query);
        assert_eq!(args.table, "Item");
        store.scan_packed(&args.table, &args.page).unwrap()
    });
    let page = page.unwrap();
    assert_eq!(page.len(), 2);
    assert_eq!(page.block(), 0);
    assert!(page.page_info().has_next_page().get());
    assert!(page.page_info().has_previous_page().get());
    inside(page.bytes(), &frame);
    inside(page.page_info().start_cursor().bytes(), &frame);
    for (index, row) in page.iter().enumerate() {
        let id = index as u32 + 1;
        assert_eq!(row.id().get(), id);
        assert_eq!(
            page.get(index).unwrap().bytes().as_ptr(),
            row.bytes().as_ptr()
        );
        inside(row.data().bytes(), &frame);
        let cursor = page.cursor(index).unwrap();
        assert_eq!(cursor, &[0, 255, id as u8]);
        inside(cursor, &frame);
    }
    assert!(page.get(2).is_none());
    assert!(page.cursor(2).is_none());
    let text = Page::after(2, "00ff00");
    let (owned, _) = exchange(table.range(text.clone()), "table_range", |body| {
        let args: args::table_range = from_pssz(body).unwrap();
        assert_eq!(args.page, text);
        to_pssz(&store.range(&args.table, &args.page).unwrap())
    });
    let owned = owned.unwrap();
    assert_eq!(owned.edges[0].cursor, "00ff01");
    assert_eq!(owned.page_info.end_cursor, "00ff02");
    assert_eq!(owned.edges[1].node.id, 2);
    let (borrowed, _) = exchange(table.scan(text), "table_scan", |_| page.bytes().to_vec());
    assert_eq!(borrowed.unwrap().bytes(), page.bytes());
}

#[test]
fn malformed_or_oversize_pages_never_expose_views() {
    testing::reset();
    let table = Table::<Item>::new();
    let mut page = sample().scan("Item", &ScanPage::first(2)).unwrap();
    let (too_many, _) = exchange(table.scan(Page::first(1)), "table_scan", |_| to_pssz(&page));
    assert!(too_many.is_err());
    page.edges[1] = ScanEdge {
        node: vec![1],
        cursor: vec![3],
    };
    let (invalid, _) = exchange(table.scan(Page::first(2)), "table_scan", |_| to_pssz(&page));
    assert!(invalid.is_err());
    let (invalid, _) = exchange(table.scan(Page::first(2)), "table_scan", |_| vec![0, 1]);
    assert!(invalid.is_err());
}

#[test]
fn packed_store_and_typed_wire_agree_even_at_empty_key_bounds() {
    let mut store = sample();
    store.tables.get_mut("Item").unwrap().insert(vec![], vec![]);
    for key in [vec![], vec![0, 255, 3], vec![88]] {
        assert_eq!(
            to_pssz(&store.get_ref("Item", &key)),
            to_pssz(&store.get("Item", &key))
        );
    }
    for page in [
        ScanPage::first(0),
        ScanPage::first(1000),
        ScanPage::last(2),
        ScanPage {
            before: Some(vec![]),
            ..ScanPage::last(2)
        },
        ScanPage {
            after: Some(vec![]),
            ..ScanPage::first(2)
        },
        ScanPage {
            before: Some(vec![1]),
            after: Some(vec![2]),
            ..ScanPage::last(2)
        },
    ] {
        let packed = store.scan_packed("Item", &page).unwrap();
        let typed = store.scan("Item", &page).unwrap();
        assert_eq!(packed, to_pssz(&typed));
        assert_eq!(from_pssz::<ScanConnection>(&packed).unwrap(), typed);
        if page.before == Some(vec![]) {
            assert!(typed.edges.is_empty());
        }
        if page.after == Some(vec![]) {
            assert_eq!(typed.edges[0].cursor, vec![0, 255, 0]);
        }
    }
    assert!(store.scan_packed("Item", &ScanPage::default()).is_err());
}

#[test]
fn query_views_borrow_and_owned_calls_reuse_the_allocation() {
    testing::reset();
    let item = Item {
        id: 4,
        data: vec![1; 4096],
    };
    let (reply, frame) = exchange(host::query_view::<Item>(host::PQL, vec![]), "query", |_| {
        to_pssz(&to_pssz(&item))
    });
    let reply = reply.unwrap();
    inside(reply.view().data().bytes(), &frame);
    assert_eq!(reply.view().data().bytes(), item.data);
    let (bad, _) = exchange(host::query_view::<Item>(host::PQL, vec![]), "query", |_| {
        vec![8]
    });
    assert!(bad.is_err());
    for typed in [true, false] {
        let call = if typed {
            host::query_as(host::PQL, vec![])
        } else {
            Remote::new(HOST).call_raw("query", vec![])
        };
        let (raw, frame) = exchange(call, "query", |_| to_pssz(&item.data));
        let raw = raw.unwrap();
        assert_eq!(raw.as_ptr() as usize, frame.start);
        assert_eq!(raw, item.data);
    }
}

#[test]
fn unpacked_envelope_preserves_provenance_and_uses_one_allocation() {
    let message = Envelope {
        instance: 44,
        request: 27,
        from: "a".into(),
        to: "b".into(),
        method: "run".into(),
        body: vec![91; 1000],
        on_behalf_of: Some(18),
        origin: Some("caller".into()),
        ..Default::default()
    };
    let bytes = to_pssz(&message);
    let address = bytes.as_ptr();
    let owned = Envelope::from_packed(bytes).unwrap();
    assert_eq!(owned, message);
    assert_eq!(owned.body.as_ptr(), address);
    assert_eq!(
        Envelope::from_packed(to_pssz(&Envelope::default())).unwrap(),
        Envelope::default()
    );
    assert!(Envelope::from_packed(vec![0, 0, 0]).is_err());
}

fn ready<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let Poll::Ready(output) = future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    else {
        panic!("expected the already received reply")
    };
    output
}

#[test]
fn each_live_item_keeps_its_own_checked_answer() {
    testing::reset();
    let mut stream = live::open_view("notes", vec![9]);
    let [request]: [Envelope; 1] = testing::sent().try_into().unwrap();
    assert_eq!(request.method, live::METHOD);
    assert_eq!(request.body, to_pssz(&(vec![9u8],)));
    let answer = |id| {
        to_pssz(&Live {
            block: id,
            pending: false,
            followed: true,
            answer: to_pssz(&Item {
                id,
                data: vec![id as u8; 2048],
            }),
        })
    };
    let first_frame = deliver(&request, NEXT, answer(11));
    let first = ready(stream.next()).unwrap().unwrap();
    let borrowed = first.answer::<Item>().unwrap();
    inside(borrowed.data().bytes(), &first_frame);
    assert_eq!(first.view().block().get(), 11);
    let second_frame = deliver(&request, NEXT, answer(12));
    let second = ready(stream.next()).unwrap().unwrap();
    inside(second.answer::<Item>().unwrap().bytes(), &second_frame);
    assert_eq!(second.answer::<Item>().unwrap().id().get(), 12);
    deliver(
        &request,
        NEXT,
        to_pssz(&Live {
            answer: vec![1],
            ..Default::default()
        }),
    );
    assert!(ready(stream.next())
        .unwrap()
        .unwrap()
        .answer::<Item>()
        .is_err());
    deliver(&request, OK, vec![]);
    assert!(ready(stream.next()).is_none());
    assert_eq!(testing::waits(), 0);
    assert_eq!(borrowed.id().get(), 11);
    inside(borrowed.data().bytes(), &first_frame);
}

#[test]
fn a_checked_watch_withdraws_and_ignores_late_answers() {
    testing::reset();
    let items = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
    let kept = items.clone();
    let watch = live::watch_view("notes", vec![], move |item| {
        kept.borrow_mut().push(item.unwrap())
    });
    testing::tick();
    let [request]: [Envelope; 1] = testing::sent().try_into().unwrap();
    let reply = to_pssz(&Live {
        answer: vec![1, 2, 3],
        ..Default::default()
    });
    let frame = deliver(&request, NEXT, reply.clone());
    drop(watch);
    testing::tick();
    assert_eq!(testing::waits(), 0);
    deliver(&request, NEXT, reply);
    assert_eq!(items.borrow().len(), 1);
    inside(items.borrow()[0].view().answer().bytes(), &frame);
}

#[test]
fn typed_streams_lend_checked_results_and_reject_bad_items() {
    testing::reset();
    let mut stream = Streaming::new(HOST).call_view(args::table_get {
        table: "Item".into(),
        key: vec![42],
    });
    let [request]: [Envelope; 1] = testing::sent().try_into().unwrap();
    let frame = deliver(&request, NEXT, to_pssz(&Some(vec![7u8; 4096])));
    let answer = ready(stream.next()).unwrap().unwrap();
    inside(answer.view().get().unwrap().bytes(), &frame);
    deliver(&request, NEXT, vec![]);
    assert!(ready(stream.next()).unwrap().is_err());
    drop(stream);
    assert_eq!(testing::waits(), 0);
}

#[test]
fn routing_borrows_the_message_header_and_payload() {
    use psibase_client_plugin::message::{view_envelope, MessageEnvelope};
    let message = MessageEnvelope {
        app: "notes".into(),
        r#type: "note".into(),
        version: 3,
        sealed: true,
        body: vec![4; 65536],
        id: Some(7),
    };
    let bytes = to_pssz(&message);
    let header = view_envelope(&bytes).unwrap();
    let frame = bytes.as_ptr() as usize..bytes.as_ptr() as usize + bytes.len();
    inside(header.app.as_bytes(), &frame);
    inside(header.r#type.as_bytes(), &frame);
    inside(header.body, &frame);
    assert_eq!(header.id, Some(7));
    assert!(header.sealed);
    assert!(view_envelope(&to_pssz(&MessageEnvelope {
        version: 0,
        ..message
    }))
    .is_err());
}

#[test]
fn separate_evidence_lists_keep_the_same_order_of_checks() {
    use host::{evidence_refs_out_of_bounds, Evidence};
    let valid = Evidence {
        claim: vec![1],
        proof: vec![0; host::MAX_PROOF],
        ..Default::default()
    };
    let invalid = Evidence::default();
    let proofs = std::iter::once(&valid).chain(std::iter::once(&valid));
    assert!(evidence_refs_out_of_bounds(proofs.clone())
        .unwrap()
        .contains("together"));
    assert!(evidence_refs_out_of_bounds(proofs.chain([&invalid]))
        .unwrap()
        .contains("claim"));
    assert!(evidence_refs_out_of_bounds(std::iter::repeat(&invalid))
        .unwrap()
        .contains("pieces"));
}
