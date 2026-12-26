//! Exercise the actual terminal dispatcher and frames against a simulated
//! plugin running the view schema. No terminal process or network is used.
use psibase_client_plugin::{
    envelope::{Envelope, HOST, NEXT, OK},
    live::Live,
    rt::testing as broker,
    term::{Frame, Key},
};
use psio::{from_pssz, to_pssz};
use tickets_cli_view::__dispatcher as terminal;
use tickets_client_api::live::{Desk, Event, Picture, Quote, Root, Ticket, Token, Usher};

struct Model(bool);
impl Picture for Model {
    fn desk(&self, after: u64, _: u32) -> Desk {
        assert_eq!(after, 0);
        Desk {
            me: "alice".into(),
            events: vec![Event {
                id: 7,
                organizer: "bob".into(),
                title: "Winter market".into(),
                venue: "Clocktower".into(),
                revision: 9,
                capacity: 20,
                issued: self.0 as u32,
                prices: vec![Quote {
                    token: 2,
                    amount: 105,
                    label: "gold".into(),
                    precision: 2,
                }],
                ..Default::default()
            }],
            tickets: if self.0 {
                vec![Ticket {
                    event: 7,
                    id: 81,
                    serial: 1,
                    owner: "alice".into(),
                    ..Default::default()
                }]
            } else {
                vec![]
            },
            ..Default::default()
        }
    }
    fn brochure(&self, id: u64, revision: u64) -> Option<String> {
        assert_eq!((id, revision), (7, 9));
        Some("# Main hall".into())
    }
    fn roster(&self, event: u64, after: u64) -> Vec<Usher> {
        assert_eq!(event, 7);
        assert!(after == 0 || after == 64);
        ((after + 1)..=65)
            .take(64)
            .map(|number| Usher {
                event,
                number,
                account: format!("door{number}"),
            })
            .collect()
    }
    fn token(&self, _: u32) -> Option<Token> {
        None
    }
}
fn message(sent: &[Envelope], method: &str) -> Envelope {
    sent.iter()
        .rev()
        .find(|r| r.method == method)
        .unwrap_or_else(|| {
            panic!(
                "no {method}: {:?}",
                sent.iter().map(|r| &r.method).collect::<Vec<_>>()
            )
        })
        .clone()
}
fn text(sent: &[Envelope]) -> String {
    let (frame,) = from_pssz::<(Frame,)>(&message(sent, "frame").body).unwrap();
    let mut grid = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
    for run in frame.runs {
        for (i, c) in run.text.chars().enumerate() {
            grid[run.y as usize][run.x as usize + i] = c;
        }
    }
    grid.into_iter()
        .map(|line| line.into_iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
fn pushed(query: &Envelope, bought: bool) -> String {
    assert_eq!(query.to, "tickets");
    let (request,) = from_pssz::<(Vec<u8>,)>(&query.body).unwrap();
    let root = Root(Box::new(Model(bought)));
    let answer = psio::graphql::service::answer(&root, &request, &Default::default());
    broker::reply(
        terminal,
        query.request,
        NEXT,
        to_pssz(&Live {
            answer,
            block: if bought { 8 } else { 7 },
            pending: false,
            followed: true,
        }),
    );
    text(&broker::sent())
}
fn enter(input: &str) -> Vec<Envelope> {
    for (i, code) in input
        .chars()
        .map(|c| c.to_string())
        .chain(std::iter::once("Enter".into()))
        .enumerate()
    {
        broker::request(
            terminal,
            HOST,
            10 + i as u64,
            "key",
            to_pssz(&(Key {
                code,
                ..Default::default()
            },)),
        );
    }
    broker::sent()
}
#[test]
fn terminal_reads_live_desk_and_brochure_then_sends_a_typed_intent() {
    broker::reset();
    broker::login(terminal, "alice", "tickets", "aabb");
    broker::request(terminal, HOST, 1, "resize", to_pssz(&(110u16, 22u16)));
    let desk = message(&broker::sent(), "live");
    let first = pushed(&desk, false);
    for s in ["Winter market", "20 left", "1.05 gold"] {
        assert!(first.contains(s), "{first}")
    }
    let received = pushed(&desk, true);
    for s in ["19 left", "#81", "prepare on phone"] {
        assert!(received.contains(s), "{received}")
    }
    let read = message(&enter("read 7"), "live");
    assert!(pushed(&read, true).contains("Main hall"));
    assert!(text(&enter("close")).contains("#81"));
    let roster = message(&enter("roster 7"), "live");
    assert!(pushed(&roster, true).contains("@door1"));
    let more = message(&enter("roster 7 64"), "live");
    assert!(pushed(&more, true).contains("@door65"));
    assert!(text(&enter("close")).contains("#81"));
    let send = message(&enter("send 81 bob"), "send");
    assert_eq!(send.to, "tickets");
    assert_eq!(send.body, to_pssz(&(81u32, "bob".to_string())));
    broker::reply(terminal, send.request, OK, to_pssz(&"tx".to_string()));
    assert!(text(&broker::sent()).contains("Confirmed"));
    // Only a fresh answer from the plugin can remove it.
    assert!(!pushed(&desk, false).contains("#81"));
    broker::reset();
}
