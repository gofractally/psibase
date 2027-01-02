use psibase_macros_derive::service;

#[service(name = "kept", tables = "::kept_tables::tables")]
mod tables_of_another_crate {}

#[service(name = "kept", tables = "crate::tables")]
mod tables_of_this_crate {}

fn main() {}
