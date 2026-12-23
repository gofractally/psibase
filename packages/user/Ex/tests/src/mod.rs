//! The exchange on a test chain with the real token service: the vector
//! driver ([`driver`]) and the direct tests ([`direct`]). Compiled as the
//! test module of the service's crate (`service/src/lib.rs`), which is
//! where the tester's host functions are (the `psibase::service` macro
//! makes them for the crate that holds the service).
#![allow(non_snake_case)]

mod bench;
mod clock;
mod direct;
mod driver;
mod events;
mod indexed;
mod join;
mod lines;
mod margin_reads;
mod proportion;
mod queries;
mod reads;
mod stage2;
mod tested;
