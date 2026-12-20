//! The exchange on a test chain with the real token service: the vector
//! driver ([`driver`]) and the direct tests ([`direct`]). Compiled as the
//! test module of the service's crate (`service/src/lib.rs`), which is
//! where the tester's host functions are (the `psibase::service` macro
//! makes them for the crate that holds the service).
#![allow(non_snake_case)]

mod bench;
mod direct;
mod direct2;
mod direct2f;
mod driver;
mod driver2;
mod emptied;
mod events;
mod far;
mod indexed;
mod join;
mod leaving;
mod measure2;
mod people;
mod proportion;
mod proportion2;
mod queries;
mod upgrade;
