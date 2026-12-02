//! The native side of psinode: the Rust port of `libraries/psibase/native`.
//!
//! So far: [`db`], the database layer (`db.hpp`, `usePsitri.cpp`), and
//! [`db_mode`], the per-database rules of the native functions that open and
//! write databases. The storage adapter under it is the crate
//! `psinode-storage`.

pub mod db;
pub mod db_mode;
