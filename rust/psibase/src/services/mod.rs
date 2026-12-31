//! Interfaces for standard services

pub mod accounts;
pub mod appstore;
pub mod auth_any;
pub mod auth_delegate;
pub mod auth_dyn;
pub mod auth_none;
pub mod auth_sig;
pub mod billing;
pub mod brotli_svc;
pub mod common_api;
pub mod cpu_limit;
pub mod credentials;
pub mod db;
pub mod dyn_ld;
pub mod events;
pub mod http_server;
pub mod ipfs;
pub mod merkle;
#[cfg(not(psibase_sdk))]
#[allow(non_snake_case)]
pub mod nft;
pub mod packages;
pub mod producers;
pub mod r_events;
pub mod r_ipfs;
#[cfg(not(psibase_sdk))]
pub mod registry;
pub mod setcode;
pub mod sites;
pub mod staged_tx;
pub mod token_types;
pub mod tokens;
pub mod transact;
pub mod verify_bls;
pub mod verify_br1;
pub mod verify_k1;
pub mod verify_r1;
pub mod virtual_server;
#[cfg(not(psibase_sdk))]
pub mod x_admin;
pub mod x_db;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
pub mod x_http;
#[cfg(not(psibase_sdk))]
pub mod x_keys;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
pub mod x_packages;
pub mod x_sites;
