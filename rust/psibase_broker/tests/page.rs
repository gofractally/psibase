//! The page route is never the background peer or Supervisor entry point,
//! even for a plugin advertising all those names in its public schema.
use psibase_broker::reflect::{Reflect, MAX_PAGE_BYTES};
use psibase_client_plugin::interface;
use psio::to_pssz;

interface! {
    pub trait Api = "demo" {
        fn echo(data:Vec<u8>,label:String) -> Vec<u8>;
        fn clear();
        fn count() -> u32;
        fn login();
        fn shared_changed();
        fn peer_pending();
        fn peer_next();
        fn peer_receive();
        fn peer_delivered();
        fn peer_chunk();
    }
}
mod events {
    use super::*;
    interface! {
        pub trait Api = "demo.events" {
            fn notified(data:Vec<u8>,ordinal:u64);
        }
    }
}
fn plugin() -> Reflect {
    let mut b = psio::pssz::schema_ir::SchemaBuilder::new();
    b.insert_interface::<api::Tag>().unwrap();
    b.insert_argument_lists::<api::Tag>().unwrap();
    b.insert_interface::<events::api::Tag>().unwrap();
    b.insert_argument_lists::<events::api::Tag>().unwrap();
    Reflect::of("demo", b.finish()).unwrap()
}

#[test]
fn page_arguments_results_and_events_use_the_registered_schema() {
    let plugin = plugin();
    let data = vec![255u8, 0, 135];
    let args = to_pssz(&(data.clone(), "ok".to_owned()));
    let event = to_pssz(&(data.clone(), u64::MAX));
    let result = to_pssz(&data);
    plugin.check_page_request("echo", &args).unwrap();
    plugin.check_page_result("echo", &result).unwrap();
    plugin.check_page_event("notified", &event).unwrap();
    assert!(plugin.check_page_event("echo", &args).is_err());
    assert!(plugin.check_page_request("notified", &event).is_err());
    assert!(plugin.check_page_request("echo", &[255]).is_err());
    assert!(plugin
        .check_page_request("echo", br#"{"data":"00","label":"ok"}"#)
        .is_err());
    assert!(plugin.check_page_result("count", &[255]).is_err());
    assert!(plugin.check_page_event("notified", &[255]).is_err());
    assert!(plugin.check_page_result("clear", &[]).is_ok());
    assert!(plugin.check_page_result("clear", &[0]).is_err());
    assert!(plugin
        .check_page_request("echo", &vec![0; MAX_PAGE_BYTES + 1])
        .is_err());
    assert!(plugin
        .check_page_request("echo", &to_pssz(&(data, "ok".to_owned(), Some(37u32))))
        .is_err());
}

#[test]
fn page_cannot_impersonate_privileged_routes_even_with_valid_packed_arguments() {
    let plugin = plugin();
    let empty = plugin.request_body("clear", "{}").unwrap();
    plugin.check_page_request("clear", &empty).unwrap();
    for method in [
        "login",
        "shared_changed",
        "peer_pending",
        "peer_next",
        "peer_receive",
        "peer_delivered",
        "peer_chunk",
    ] {
        let args = plugin.request_body(method, "{}").unwrap();
        let err = plugin.check_page_request(method, &args).unwrap_err();
        assert!(err.to_string().contains("Supervisor"), "{method}: {err}");
    }
}
