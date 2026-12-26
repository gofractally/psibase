//! Drive a real contract-2 dispatcher with a broker, a typed service
//! snapshot, two page windows and the same event bytes the node emits.
use psibase::UiEvents;
use psibase_client_plugin::{
    envelope::{Envelope, ERROR, NEXT, OK},
    host::{self, api::args, Update},
    live::Live,
    rt::testing as broker,
};
use psio::{from_pssz, to_pssz};
use tickets_client_plugin::{__dispatcher as plugin, picture};
use tickets_core::{
    query::{Query, Read},
    Desk, Event, Receipt, Scan, Ticket, TicketsUi, TICKETS,
};

psio_pql_macros::pql_query! {
    mod shown,
    schema="api/schema.bin",
    query="query($after:UInt64!) { desk(after:$after){me events{id issued} tickets{id used}} }",
}
psio_pql_macros::pql_query! {
    mod subset,
    schema="api/node.bin",
    query="{desk {events{id issued} tickets{id used}}}",
}

psio_pql_macros::pql_query! {
    mod texts,
    schema="api/schema.bin",
    query="query($ids:[UInt64!]!, $revision:UInt64!) { brochures(ids:$ids, revision:$revision) }",
}
psio_pql_macros::pql_query! {
    mod ids_only,
    schema="api/schema.bin",
    query="{desk {events{id}}}",
}

struct Data(Desk);
impl Read for Data {
    fn desk(&self, after: u64, first: u32) -> Desk {
        let mut rows = self.0.clone();
        rows.events.retain(|e| e.id > after);
        rows.events.truncate(first as usize);
        rows.tickets.retain(|t| u64::from(t.id) > after);
        rows.tickets.truncate(first as usize);
        rows
    }
    fn brochure(&self, id: u64, revision: u64) -> Option<String> {
        match (id, revision) {
            (1, 1) => Some("x".repeat(tickets_core::MAX_BROCHURE)),
            (2, 1) => Some("Schedule".into()),
            _ => None,
        }
    }
    fn receipt(&self, _: u64, _: u32) -> Option<Receipt> {
        None
    }
    fn scan(&self, event: u64, id: u32) -> Option<Scan> {
        let t = self
            .0
            .tickets
            .iter()
            .find(|t| t.id == id && t.event == event)?;
        Some(Scan {
            event,
            id,
            used: t.used,
            revision: t.revision,
            key: t.key.clone(),
            context: t.context.clone(),
            eligible: t.used == 0,
        })
    }
}

fn event(change: TicketsUi) -> Vec<u8> {
    let index = change.ui_event_bit();
    let mut body = 18u16.to_le_bytes().to_vec();
    body.extend_from_slice(&TICKETS.value.to_le_bytes());
    body.extend_from_slice(&((1u64 << 56) | (1u64 << index)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&change.into_data());
    body
}
fn start() {
    broker::reset();
    broker::login(plugin, "alice", "tickets", "aabb");
    let _ = broker::sent();
}
fn open(id: u64, after: u64) {
    let body = shown::Variables { after }.request().unwrap();
    broker::request(plugin, "tickets/view", id, "live", to_pssz(&(body,)));
}
fn single() -> Envelope {
    let sent = broker::sent();
    assert_eq!(
        sent.len(),
        1,
        "{:?}",
        sent.iter().map(|r| &r.method).collect::<Vec<_>>()
    );
    sent.into_iter().next().unwrap()
}
fn assert_message(reply: Envelope, after: u64, count: usize, issued: u32) {
    assert_eq!(reply.method, NEXT, "{:?}", from_pssz::<String>(&reply.body));
    let live = from_pssz::<Live>(&reply.body).unwrap();
    let shown::Answer::Data {
        data: Some(data), ..
    } = shown::read(&live.answer).unwrap()
    else {
        panic!()
    };
    assert_eq!(data.desk.me, "alice");
    assert_eq!(data.desk.events.len(), count);
    assert_eq!(data.desk.events[0].id, after + 1);
    assert_eq!(data.desk.events[0].issued, issued);
}
fn update(socket: u64, block: u32, answer: Option<Vec<u8>>, events: Vec<TicketsUi>) {
    broker::reply(
        plugin,
        socket,
        NEXT,
        to_pssz(&Update {
            block,
            answer,
            events: events.into_iter().map(event).collect(),
        }),
    );
}
fn service(d: &Desk, q: &[u8]) -> Vec<u8> {
    psio::graphql::service::answer(&Query(Box::new(Data(d.clone()))), q, &Default::default())
}

#[test]
fn simultaneous_windows_and_subsets_are_local_after_first_read() {
    start();
    open(10, 0);
    let request = single();
    assert_eq!(request.method, "subscribe");
    let q = from_pssz::<args::subscribe>(&request.body).unwrap().request;
    assert_eq!(q.content_type, host::PQL);
    let mut desk = Desk {
        events: (1..=65)
            .map(|id| Event {
                id,
                organizer: TICKETS,
                title: format!("Show {id}"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    update(request.request, 5, Some(service(&desk, &q.body)), vec![]);
    assert_message(single(), 0, 64, 0);
    update(request.request, 6, None, vec![]);
    assert_message(single(), 0, 64, 0);
    open(11, 0);
    assert_message(single(), 0, 64, 0);
    let sub = subset::Variables {}.request().unwrap();
    for bytes in [&q.body, &q.body, &sub] {
        assert_eq!(picture::local(bytes).unwrap(), service(&desk, bytes));
    }
    assert!(broker::sent().is_empty());
    open(12, 64);
    let read = single();
    assert_eq!(read.method, "query");
    let second = from_pssz::<args::query>(&read.body).unwrap().request;
    assert_eq!(second.content_type, host::PQL);
    broker::reply(
        plugin,
        read.request,
        OK,
        to_pssz(&service(&desk, &second.body)),
    );
    assert_message(single(), 64, 1, 0);
    // The same block can be delivered in more than one message.
    for count in 1..=2 {
        desk.events[0].issued = count;
        desk.tickets = vec![Ticket {
            id: 77,
            owner: TICKETS,
            used: count,
            ..Default::default()
        }];
        update(
            request.request,
            7,
            None,
            vec![
                TicketsUi::Event {
                    event: desk.events[0].clone(),
                },
                TicketsUi::Ticket {
                    ticket: desk.tickets[0].clone(),
                },
            ],
        );
        let answers = broker::sent();
        assert_eq!(answers.len(), 3);
        for answer in answers {
            if answer.in_reply_to == Some(12) {
                assert_message(answer, 64, 1, 0)
            } else {
                assert_message(answer, 0, 64, count)
            }
        }
        for bytes in [&q.body, &second.body, &sub] {
            assert_eq!(picture::local(bytes).unwrap(), service(&desk, bytes));
        }
    }
    desk.tickets.clear();
    update(request.request, 8, None, vec![TicketsUi::Lost { id: 77 }]);
    assert!(broker::sent().iter().all(|r| r.method == NEXT));
    assert_eq!(picture::local(&sub).unwrap(), service(&desk, &sub));
}

#[test]
fn subscriptions_track_selected_values_and_batch_immutable_text() {
    start();
    open(10, 0);
    let request = single();
    let q = from_pssz::<args::subscribe>(&request.body).unwrap().request;
    let mut desk = Desk {
        events: vec![Event {
            id: 1,
            organizer: TICKETS,
            revision: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    update(request.request, 5, Some(service(&desk, &q.body)), vec![]);
    assert_message(single(), 0, 1, 0);
    update(request.request, 6, None, vec![]);
    assert_message(single(), 0, 1, 0);

    // Different readers on the same page select different fields.
    let selection = ids_only::Variables {}.request().unwrap();
    broker::request(plugin, "tickets/view", 11, "live", to_pssz(&(selection,)));
    assert_eq!(single().method, NEXT);

    // Duplicate IDs and missing entries preserve their positions in the reply.
    let selection = texts::Variables {
        ids: vec![2, 1, 2, 3],
        revision: 1,
    }
    .request()
    .unwrap();
    broker::request(
        plugin,
        "tickets/view",
        12,
        "live",
        to_pssz(&(selection.clone(),)),
    );
    let body = single();
    assert_eq!(body.method, "query");
    let query = from_pssz::<args::query>(&body.body).unwrap().request;
    assert_eq!(query.content_type, host::PQL);
    let response = service(&desk, &query.body);
    broker::reply(plugin, body.request, OK, to_pssz(&response));
    let reply = single();
    assert_eq!(reply.method, NEXT);
    let live = from_pssz::<Live>(&reply.body).unwrap();
    let texts::Answer::Data {
        data: Some(data), ..
    } = texts::read(&live.answer).unwrap()
    else {
        panic!()
    };
    assert_eq!(
        data.brochures.unwrap(),
        vec![
            Some("Schedule".into()),
            Some("x".repeat(tickets_core::MAX_BROCHURE)),
            Some("Schedule".into()),
            None
        ]
    );
    broker::request(plugin, "tickets/view", 13, "live", to_pssz(&(selection,)));
    assert_eq!(single().method, NEXT); // served from cache
    update(
        request.request,
        7,
        None,
        vec![TicketsUi::Changed { id: 912 }],
    );
    assert!(broker::sent().is_empty());
    update(
        request.request,
        8,
        None,
        vec![TicketsUi::Issued {
            event: 1,
            revision: 1,
            issued: 1,
        }],
    );
    let row = single();
    assert_eq!(row.in_reply_to, Some(10));
    assert_message(row, 0, 1, 1);
    update(
        request.request,
        9,
        None,
        vec![TicketsUi::Issued {
            event: 1,
            revision: 1,
            issued: 1,
        }],
    );
    assert!(broker::sent().is_empty());

    // Do not apply a count to different event terms. Refill only this page.
    update(
        request.request,
        10,
        None,
        vec![TicketsUi::Issued {
            event: 1,
            revision: 2,
            issued: 2,
        }],
    );
    let reads = broker::sent();
    assert!(!reads.is_empty());
    desk.events[0].revision = 2;
    desk.events[0].issued = 2;
    for read in reads {
        assert_eq!(read.method, "query");
        let query = from_pssz::<args::query>(&read.body).unwrap().request;
        broker::reply(
            plugin,
            read.request,
            OK,
            to_pssz(&service(&desk, &query.body)),
        );
    }
    assert_message(single(), 0, 1, 2);
}

#[test]
fn another_app_cannot_open_a_private_query_or_submit_a_ticket() {
    start();
    for (method, body) in [
        ("live", to_pssz(&(vec![1u8],))),
        ("withdraw", to_pssz(&(1u32,))),
    ] {
        broker::request(plugin, "other/view", 7, method, body);
        assert_eq!(single().method, ERROR);
    }
}

fn answer(method: &str, result: Vec<u8>) -> Envelope {
    let request = single();
    assert_eq!(
        request.method,
        method,
        "{:?}",
        from_pssz::<String>(&request.body)
    );
    broker::reply(plugin, request.request, OK, result);
    request
}

fn applied() -> Vec<u8> {
    to_pssz(&host::Applied {
        id: "1234".into(),
        answers: None,
        block: Some(psibase_client_plugin::stamp::Stamp {
            number: 8,
            id: "head".into(),
        }),
    })
}

#[test]
fn approvals_precede_payment_and_the_transaction_is_atomic() {
    use tokens_client_api::{api::args as wallet, Address};
    let key = vec![4u8; 32];
    start();
    for approved in [false, true] {
        let args = (17u64, 55u32, 2u64, false, 3u32, 1200u64, key.clone());
        broker::request(plugin, "tickets/view", 11, "buy", to_pssz(&args));
        let approve = answer("prepare_accept", Vec::new());
        assert_eq!(approve.to, "nft");
        assert_eq!(approve.body, to_pssz(&(55u32, "Accept ticket".to_string())));
        let decimal = answer("to_decimal", to_pssz(&"12.00".to_string()));
        assert_eq!(decimal.to, "tokens");
        assert_eq!(decimal.body, to_pssz(&(3u32, 1200u64)));
        answer("tx_open", to_pssz(&34u64));
        let add = |method: &str, data: Vec<u8>| {
            let request = answer("tx_add", Vec::new());
            let action = from_pssz::<args::tx_add>(&request.body).unwrap();
            assert_eq!(action.handle, 34);
            assert_eq!(
                action.actions,
                vec![host::Action {
                    method: method.into(),
                    data
                }]
            );
        };
        add("open", to_pssz(&(3u32,)));
        let payment = answer("request_payment", to_pssz(&approved));
        let pay = from_pssz::<wallet::request_payment>(&payment.body).unwrap();
        assert_eq!(pay.tx, 34);
        assert_eq!(pay.from, Address::own("alice"));
        assert_eq!(pay.to, Address::held("tickets", "alice", 16));
        assert_eq!(pay.amount, "12.00");
        assert!(pay.standing.is_none());
        if !approved {
            answer("tx_drop", Vec::new());
            assert_eq!(single().method, ERROR);
            continue;
        }
        add("buy", to_pssz(&(17u64, 55u32, 2u64, false, 3u32, 1200u64)));
        let debit = answer("accept", Vec::new());
        assert_eq!(debit.to, "nft");
        assert_eq!(
            debit.body,
            to_pssz(&(34u64, 55u32, "Accept ticket".to_string()))
        );
        add("bind", to_pssz(&(55u32, 0u64, key.clone())));
        answer("tx_submit", applied());
        let receipt = single();
        assert_eq!(receipt.method, OK);
        assert_eq!(from_pssz::<u32>(&receipt.body).unwrap(), 55);
    }
}

#[test]
fn only_a_confirmed_scan_gives_admission() {
    use p256::ecdsa::{signature::Signer, Signature, SigningKey};
    let key = SigningKey::from_slice(&[1; 32]).unwrap();
    let point = key.verifying_key().to_encoded_point(true);
    let issued = 1_800_000_059u32;
    let message = [&b"tickets/admit/v1"[..], &[4; 32], &issued.to_le_bytes()].concat();
    let sig: Signature = key.sign(&message);
    let low = sig.normalize_s().unwrap_or(sig);
    let id = 0xff00fe01u32;
    let event = 7u64;
    let code = [
        &id.to_le_bytes()[..],
        &issued.to_le_bytes(),
        &low.to_bytes(),
    ]
    .concat();
    let desk = Desk {
        tickets: vec![Ticket {
            event,
            id,
            context: vec![4; 32],
            key: psibase::sha256(point.as_bytes()).to_vec(),
            ..Default::default()
        }],
        ..Default::default()
    };
    start();
    let lookup = || {
        let read = single();
        assert_eq!(read.method, "query");
        let q = from_pssz::<args::query>(&read.body).unwrap().request;
        assert_eq!(q.content_type, host::PQL);
        broker::reply(plugin, read.request, OK, to_pssz(&service(&desk, &q.body)));
    };
    for included in [false, true] {
        broker::request(
            plugin,
            "tickets/view",
            11,
            "consume",
            to_pssz(&(event, code.clone())),
        );
        lookup();
        let request = answer(
            "submit_with",
            if included {
                applied()
            } else {
                to_pssz(&host::Applied::default())
            },
        );
        let submit = from_pssz::<args::submit_with>(&request.body).unwrap();
        assert_eq!(submit.actions.len(), 1);
        let action = &submit.actions[0];
        assert_eq!(action.method, "consume");
        let (e, n, t, nonce) = from_pssz::<(u64, u32, u32, u64)>(&action.data).unwrap();
        assert_eq!((e, n, t), (event, id, issued));
        assert_ne!(nonce, 0);
        let evidence = &submit.evidence[0];
        assert_eq!(evidence.verify_service, "verify-tkt");
        assert_eq!(&evidence.proof[..33], point.as_bytes());
        assert_eq!(&evidence.proof[33..], &code[8..]);
        if included {
            let receipt = single();
            assert_eq!(receipt.method, OK);
            assert_eq!(from_pssz::<String>(&receipt.body).unwrap(), "Admit one");
        } else {
            lookup();
            assert_eq!(single().method, ERROR);
        }
    }
}

#[test]
fn saved_pass_waits_only_for_its_own_confirmation_block() {
    start();
    open(11, 0);
    let request = single();
    let q = from_pssz::<args::subscribe>(&request.body).unwrap().request;
    update(
        request.request,
        5,
        Some(service(&Desk::default(), &q.body)),
        vec![],
    );
    assert_eq!(single().method, NEXT);
    update(request.request, 6, None, vec![]);
    assert_eq!(single().method, NEXT);
    broker::request(
        plugin,
        "tickets/view",
        12,
        "bind",
        to_pssz(&(1234u32, 1u64, vec![7u8; 32])),
    );
    let before = broker::sent();
    let submit = before.iter().find(|r| r.method == "submit").unwrap();
    assert!(before
        .iter()
        .filter(|r| r.method == NEXT)
        .any(|r| from_pssz::<Live>(&r.body).unwrap().pending));
    broker::reply(plugin, submit.request, OK, applied());
    let after = broker::sent();
    assert!(after.iter().any(|r| r.method == OK));
    assert!(after
        .iter()
        .filter(|r| r.method == NEXT)
        .all(|r| from_pssz::<Live>(&r.body).unwrap().pending));
    update(request.request, 7, None, vec![]);
    assert!(broker::sent().is_empty());
    update(request.request, 8, None, vec![]);
    let current = from_pssz::<Live>(&single().body).unwrap();
    assert!(!current.pending);
    assert_eq!(current.block, 8);
}
