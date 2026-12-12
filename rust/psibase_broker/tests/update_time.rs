//! `psibase_client_plugin::host::Update::time`: the block's time on a
//! block's own notice. What must hold for a host and plugins that were
//! built before and after the member was added.

use psibase_broker::reflect::Reflect;
use psibase_client_plugin::host::{self, Update};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// `Update` as it was before the member.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
struct Before {
    block: u32,
    answer: Option<Vec<u8>>,
    events: Vec<Vec<u8>>,
}

/// The host's interface as the broker reads a host's JSON reply by (wasm.rs `host_schema`).
fn host_schema() -> Reflect {
    let mut builder = psio::pssz::schema_ir::SchemaBuilder::new();
    builder.insert_interface::<host::api::Tag>().expect("the host's interface");
    builder.insert_argument_lists::<host::api::Tag>().expect("the host's interface");
    Reflect::of("host", builder.finish()).expect("the host's interface")
}

const TIME: i64 = 1_797_093_541_500_000;

#[test]
fn the_brokers_packing_of_a_hosts_reply_carries_the_time() {
    let schema = host_schema();
    let body = schema.result_body("subscribe", &format!(r#"{{"block":41,"answer":null,"events":[],"time":{TIME}}}"#)).unwrap();
    assert_eq!(psio::from_pssz::<Update>(&body).unwrap(), Update { block: 41, answer: None, events: vec![], time: Some(TIME) });
}

#[test]
fn a_reply_that_says_no_time_is_packed_as_none() {
    let schema = host_schema();
    // `time: null`: an answer, a message with events.
    let body = schema.result_body("subscribe", r#"{"block":41,"answer":null,"events":["0102"],"time":null}"#).unwrap();
    assert_eq!(psio::from_pssz::<Update>(&body).unwrap(), Update { block: 41, answer: None, events: vec![vec![1, 2]], time: None });
    // No `time` at all: a host's script from before the member.
    let body = schema.result_body("subscribe", r#"{"block":41,"answer":null,"events":[]}"#).unwrap();
    assert_eq!(psio::from_pssz::<Update>(&body).unwrap(), Update { block: 41, answer: None, events: vec![], time: None });
}

#[test]
fn an_update_packed_before_the_member_is_read_with_no_time() {
    let old = Before { block: 7, answer: Some(vec![1, 2, 3]), events: vec![vec![9]] };
    let read: Update = psio::from_pssz(&psio::to_pssz(&old)).unwrap();
    assert_eq!(read, Update { block: 7, answer: Some(vec![1, 2, 3]), events: vec![vec![9]], time: None });
}

#[test]
fn a_plugin_built_before_the_member_reads_an_update_that_has_it() {
    let new = Update { block: 7, answer: Some(vec![1, 2, 3]), events: vec![vec![9]], time: Some(TIME) };
    let read: Before = psio::from_pssz(&psio::to_pssz(&new)).unwrap();
    assert_eq!(read, Before { block: 7, answer: Some(vec![1, 2, 3]), events: vec![vec![9]] });
    let none = Update { block: 8, answer: None, events: vec![], time: None };
    assert_eq!(psio::from_pssz::<Before>(&psio::to_pssz(&none)).unwrap(), Before { block: 8, answer: None, events: vec![] });
}
