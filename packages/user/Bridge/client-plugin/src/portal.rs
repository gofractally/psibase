//! THE RELAY APP'S PLUGIN, ASKED FOR WHAT CONNECTING A NETWORK NEEDS: the
//! one module that knows those three calls. They are asked through the
//! host (the supervisor) as every call of another app's plugin is; relay's
//! plugin decides by its own rule, attaches its evidence to the open
//! transaction and adds ITS OWN actions; the bridge adds none.
//!
//! The calls are relay's (`register_from`, `export_name`, `set_name_from`;
//! its builder's branch `claude/relay-portal`). They are asked BY NAME
//! here, with their arguments and answers packed as that branch gives
//! them, so that this builds before that branch is merged: on a tree
//! whose relay plugin has no such call the host refuses it, and the page
//! says that this network cannot connect another from a browser yet.
//! When the branch is in, these become calls of relay's typed interface
//! and this comment goes.

use crate::carrier;
use psibase_client_plugin::{Error, Remote, Result};

fn relay() -> Remote {
    Remote::new(carrier::SERVICE)
}

/// `Registered { channel (hex), chain (hex), claim (pssz DescentClaim), held }`.
pub struct Registered {
    pub channel: String,
    pub chain: String,
    pub held: bool,
}

/// `Named { held, checkpoint, events, serial, time, name }`: what is shown of it.
pub struct Named {
    pub name: String,
}

fn unreadable(what: &str) -> Error {
    Error::new(format!("the relay app's answer to {what} could not be read"))
}

/// Registers the network `claim` proves, in the transaction `tx`.
pub async fn register_from(tx: u64, claim: Vec<u8>) -> Result<Registered> {
    let answer = relay().call_raw("register_from", psio::to_pssz(&(tx, claim))).await?;
    let (channel, chain, _claim, held) = psio::from_pssz::<(String, String, Vec<u8>, bool)>(&answer).map_err(|_| unreadable("register_from"))?;
    Ok(Registered { channel, chain, held })
}

/// This network's own name, proven: bytes for another network's page.
pub async fn export_name() -> Result<Vec<u8>> {
    let answer = relay().call_raw("export_name", psio::to_pssz(&(None::<u32>,))).await?;
    psio::from_pssz::<Vec<u8>>(&answer).map_err(|_| unreadable("export_name"))
}

/// Sets the proven name of `channel`, in the transaction `tx`.
pub async fn set_name_from(tx: u64, name: Vec<u8>, channel: String) -> Result<Named> {
    let answer = relay().call_raw("set_name_from", psio::to_pssz(&(tx, name, channel))).await?;
    let (_held, _checkpoint, _events, _serial, _time, name) = psio::from_pssz::<(bool, Option<Vec<u8>>, Vec<u8>, u32, i64, String)>(&answer).map_err(|_| unreadable("set_name_from"))?;
    Ok(Named { name })
}
