use psibase_macros_derive::service;

#[service(name = "kept", interface = "the interface")]
mod interface_that_is_no_path {}

#[service(
    name = "kept",
    interface = "kept_interface::service",
    tables = "crate::the tables"
)]
mod tables_that_are_no_path {}

fn main() {}
