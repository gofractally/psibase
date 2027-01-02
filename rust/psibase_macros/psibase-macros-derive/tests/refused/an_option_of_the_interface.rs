use psibase_macros_derive::service;

#[service(
    name = "kept",
    interface = "kept_interface::service",
    constant = "KEPT"
)]
mod constant {}

#[service(
    name = "kept",
    interface = "kept_interface::service",
    actions = "Calls"
)]
mod actions {}

#[service(
    name = "kept",
    interface = "kept_interface::service",
    wrapper = "Caller"
)]
mod wrapper {}

#[service(
    name = "kept",
    interface = "kept_interface::service",
    structs = "arguments"
)]
mod structs {}

#[service(
    name = "kept",
    interface = "kept_interface::service",
    history_events = "History"
)]
mod history_events {}

#[service(
    name = "kept",
    interface = "kept_interface::service",
    merkle_events = "Merkle"
)]
mod merkle_events {}

#[service(
    name = "kept",
    interface = "kept_interface::service",
    event_structs = "events"
)]
mod event_structs {}

#[service(
    name = "kept",
    interface = "kept_interface::service",
    pub_constant = false
)]
mod pub_constant {}

#[service(name = "kept", interface = "kept_interface::service", gql = false)]
mod gql {}

fn main() {}
