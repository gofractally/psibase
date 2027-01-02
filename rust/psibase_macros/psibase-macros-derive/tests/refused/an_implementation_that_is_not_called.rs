use psibase_macros_derive::service;

#[service(name = "kept", interface = "kept_interface::service", dispatch = false)]
mod service {}

fn main() {}
