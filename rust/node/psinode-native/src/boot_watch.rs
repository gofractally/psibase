//! What a node says in its log of the chain's boot. Node-local: it reads
//! a row and writes log lines, and nothing reads what it keeps.
//!
//! A chain is booted by a first block whose transaction names the hashes
//! of the transactions that follow (`transact::startBoot`); `transact`
//! takes each from its list as it is applied and ends the boot
//! (`finishBoot`) when none is left. The list is `transact`'s status row.
//! The transactions come from whoever boots (a command, the admin page)
//! one at a time, over minutes on a slow link, and a node logs no request
//! that succeeds: without these lines nobody at the machine can tell a
//! boot that is complete from one that is still arriving or has stopped
//! half-way.

use crate::db::{ConstRevisionPtr, Database};
use crate::system_context::SystemContext;
use psibase::{AccountNumber, Checksum256, DbId};

/// `SystemService::TransactStatus` (table 0 of `transact`, a singleton).
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[allow(non_snake_case)]
struct TransactStatus {
    enforceAuth: bool,
    bootTransactions: Option<Vec<Checksum256>>,
}

/// What the row says of the boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    /// No row: no chain yet.
    NoChain,
    /// This many named transactions are still to come.
    ToCome(usize),
    /// The boot has ended.
    Ended,
}

/// The log lines of one node's view of the boot.
#[derive(Debug, Default)]
pub struct BootWatch {
    /// The boot has ended, or the chain was past it when first looked at:
    /// the row is not read again.
    done: bool,
    /// How many transactions the boot named (the most seen to come).
    named: usize,
    /// How many were to come at the last look.
    to_come: Option<usize>,
}

impl BootWatch {
    /// After a block: the line to log, if what the row says has changed.
    pub fn seen(&mut self, boot: Boot) -> Option<String> {
        if self.done {
            return None;
        }
        match boot {
            Boot::NoChain => None,
            Boot::ToCome(left) => {
                self.named = self.named.max(left);
                if self.to_come == Some(left) {
                    return None;
                }
                self.to_come = Some(left);
                Some(format!(
                    "The chain's boot: {} of the {} transactions it named are applied, {left} to come",
                    self.named - left,
                    self.named
                ))
            }
            Boot::Ended => {
                self.done = true;
                // A chain that was past its boot when this node first
                // looked: nothing to say.
                self.to_come.map(|_| {
                    format!(
                        "The chain's boot is complete: all {} transactions it named are applied",
                        self.named
                    )
                })
            }
        }
    }

    /// After a block with this state: reads the row and logs what changed.
    /// A row that cannot be read is no reason to stop anything.
    pub fn after_block(&mut self, system: &SystemContext, revision: Option<&ConstRevisionPtr>) {
        if self.done {
            return;
        }
        let Some(revision) = revision else {
            return;
        };
        let db = Database::new(system.shared_database.clone(), revision.clone());
        let read = (|| -> crate::error::Result<Boot> {
            let _session = db.start_read()?;
            Ok(match db.kv_get_raw(DbId::Service, &status_key())? {
                None => Boot::NoChain,
                Some(row) => match psio::from_pssz::<TransactStatus>(&row) {
                    Ok(TransactStatus {
                        bootTransactions: Some(list),
                        ..
                    }) => Boot::ToCome(list.len()),
                    // (A row this build cannot read is not a boot it can
                    // follow.)
                    _ => Boot::Ended,
                },
            })
        })();
        match read {
            Ok(boot) => {
                if let Some(line) = self.seen(boot) {
                    log::info!(target: "chain", "{line}");
                }
            }
            Err(e) => log::debug!(target: "chain", "the boot's state was not read: {e}"),
        }
    }
}

fn status_key() -> Vec<u8> {
    let transact: AccountNumber = "transact".parse().expect("a name");
    let mut key = psio::to_key(&(transact, 0u16));
    key.extend_from_slice(&psio::to_key(&0u8));
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boot_is_told_as_it_goes_and_when_it_ends() {
        let mut watch = BootWatch::default();
        assert_eq!(watch.seen(Boot::NoChain), None);
        assert_eq!(
            watch.seen(Boot::ToCome(3)).as_deref(),
            Some("The chain's boot: 0 of the 3 transactions it named are applied, 3 to come")
        );
        // A block without one of them: nothing new
        assert_eq!(watch.seen(Boot::ToCome(3)), None);
        assert_eq!(
            watch.seen(Boot::ToCome(1)).as_deref(),
            Some("The chain's boot: 2 of the 3 transactions it named are applied, 1 to come")
        );
        assert_eq!(
            watch.seen(Boot::Ended).as_deref(),
            Some("The chain's boot is complete: all 3 transactions it named are applied")
        );
        // Said once
        assert_eq!(watch.seen(Boot::Ended), None);
        assert_eq!(watch.seen(Boot::ToCome(2)), None);
    }

    #[test]
    fn a_chain_past_its_boot_is_not_spoken_of() {
        let mut watch = BootWatch::default();
        assert_eq!(watch.seen(Boot::Ended), None);
        assert!(watch.done);
    }
}
