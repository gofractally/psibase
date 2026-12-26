//! Transaction bytes belong to the pinned Transact service. Only the trusted
//! native capture selects a format; a script cannot downgrade proof checking.
use super::*;
use psibase::{BlockInfo, Claim, Tapos, TimePointSec};

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
pub(super) enum Format {
    // Original snapshots didn't have a transactionFormat field.
    #[default]
    Suffix,
    SignedHead,
}

// Keep the old ABI local. All callers and current kits use SDK types.
#[derive(psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
struct LegacyTapos {
    expiration: TimePointSec,
    suffix: u32,
    flags: u16,
    index: u8,
}

#[derive(psio::PsszPack, psio::PsszUnpack)]
struct LegacyTransaction {
    tapos: LegacyTapos,
    actions: Vec<Action>,
    claims: Vec<Claim>,
}

#[derive(psio::PsszPack)]
struct LegacyProcessArgs {
    transaction: psio::pssz::Nested<LegacyTransaction>,
}

/// Both the native scenario and live sessions always name the current head.
/// Time jumps advance the pending block but leave this head unchanged.
pub(super) struct Wire {
    format: Format,
    id: psibase::Checksum256,
    index: u8,
}
impl Wire {
    pub fn new(format: Format, head: &BlockInfo) -> Self {
        Self {
            format,
            id: head.blockId,
            index: psibase::recent_block_slots(head.header.blockNum).0,
        }
    }
    pub fn from_state(format: Format, chain: &Chain) -> R<Self> {
        let row = chain
            .rows
            .get(&(2, psio::to_key(&psibase::status_key())))
            .ok_or("Missing status")?;
        let status: psibase::StatusRow = psio::from_pssz(row).map_err(err)?;
        Ok(Self::new(
            format,
            status.head.as_ref().ok_or("Missing local head")?,
        ))
    }
    fn suffix(&self) -> u32 {
        u32::from_le_bytes(self.id[28..].try_into().unwrap())
    }
    fn legacy(&self, tx: &Transaction) -> LegacyTransaction {
        LegacyTransaction {
            tapos: LegacyTapos {
                expiration: tx.tapos.expiration,
                suffix: self.suffix(),
                flags: tx.tapos.flags,
                index: tx.tapos.refBlockIndex,
            },
            actions: tx.actions.clone(),
            claims: tx.claims.clone(),
        }
    }
    pub fn decode(&self, data: &str) -> R<Transaction> {
        let bytes = hex(data).map_err(err)?;
        let tx = match self.format {
            Format::Suffix => {
                let old: LegacyTransaction = psio::from_pssz(&bytes).map_err(err)?;
                if old.tapos.suffix != self.suffix() {
                    return Err("Native transaction has wrong block suffix".into());
                }
                Transaction {
                    tapos: Tapos {
                        expiration: old.tapos.expiration,
                        flags: old.tapos.flags,
                        refBlockIndex: old.tapos.index,
                        claimBudget: 0,
                    },
                    actions: old.actions,
                    claims: old.claims,
                }
            }
            Format::SignedHead => psio::from_pssz(&bytes).map_err(err)?,
        };
        if tx.tapos.refBlockIndex != self.index {
            return Err("Native transaction does not name the captured head".into());
        }
        Ok(tx)
    }
    pub fn pack(&self, tx: &Transaction) -> Vec<u8> {
        match self.format {
            Format::Suffix => to_pssz(&self.legacy(tx)),
            Format::SignedHead => to_pssz(tx),
        }
    }
    pub fn tapos(&self, clock: u32, claims: usize) -> R<Tapos> {
        use psibase::claim_gas::{budget, DEFAULT_PAIR, SIGNATURE_CHECK};
        Ok(Tapos {
            expiration: TimePointSec::from_ticks(i64::from(clock) + 2),
            flags: 0,
            refBlockIndex: self.index,
            claimBudget: match self.format {
                Format::Suffix => 0,
                Format::SignedHead => budget(DEFAULT_PAIR, &vec![SIGNATURE_CHECK; claims])
                    .ok_or("Claims exceed the test chain budget")?,
            },
        })
    }
    // Run each verifier in the same isolated execution as Transact. The
    // transaction id remains the hash of the packed transaction in both ABIs.
    pub fn transaction(&self, tx: &Transaction, proofs: &[Vec<u8>]) -> R<([u8; 32], Vec<Action>)> {
        use psio::pssz::Nested;
        if tx.claims.len() != proofs.len() {
            return Err("Missing proof".into());
        }
        let (id, digest, body) = match self.format {
            Format::Suffix => {
                let transaction = Nested::new(&self.legacy(tx)).map_err(err)?;
                let id = sha256(transaction.bytes());
                (id, id, to_pssz(&LegacyProcessArgs { transaction }))
            }
            Format::SignedHead => {
                let transaction = Nested::new(tx).map_err(err)?;
                let id = sha256(transaction.bytes());
                (
                    id,
                    psibase::signed_hash(&self.id, &id),
                    to_pssz(&ProcessTransactionArgs { transaction }),
                )
            }
        };
        let mut actions = Vec::with_capacity(proofs.len() + 1);
        for (claim, proof) in tx.claims.iter().zip(proofs) {
            if claim.service != account!("verify-tkt") {
                return Err("Unrecognized proof verifier".into());
            }
            actions.push(psibase::make_verify(&digest, claim, proof));
        }
        actions.push(Action {
            sender: Account::default(),
            service: account!("transact"),
            method: Default::default(),
            rawData: body,
        });
        Ok((id, actions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_and_current_transactions_use_their_own_headers() {
        let (reference, _, state) = baseline().unwrap();
        let captured = Wire::from_state(reference.format, &state).unwrap();
        let current = Wire::from_state(Format::SignedHead, &state).unwrap();
        for step in &reference.steps {
            let mut tx = captured.decode(&step.transaction).unwrap();
            assert_eq!(hx(captured.pack(&tx)), step.transaction);
            tx.tapos = current.tapos(reference.clock, tx.claims.len()).unwrap();
            assert_eq!(tx.tapos.claimBudget == 0, tx.claims.is_empty());
            let bytes = to_pssz(&tx);
            assert_eq!(current.decode(&hx(&bytes)).unwrap(), tx);
            let proofs = step
                .proofs
                .iter()
                .map(|p| hex(p).unwrap())
                .collect::<Vec<_>>();
            let (id, actions) = current.transaction(&tx, &proofs).unwrap();
            assert_eq!(id, sha256(&bytes));
            let args: ProcessTransactionArgs =
                psio::from_pssz(&actions.last().unwrap().rawData).unwrap();
            assert_eq!(args.transaction.bytes(), bytes);
            for proof in &actions[..proofs.len()] {
                let args: psibase::VerifyArgs = psio::from_pssz(&proof.rawData).unwrap();
                assert_eq!(args.transactionHash, psibase::signed_hash(&current.id, &id));
            }
        }
    }

    #[test]
    fn get_transaction_returns_current_sdk_bytes() {
        let (reference, mut manifest, mut state) = baseline().unwrap();
        let mut vm = Runtime::new(&[]).unwrap();
        if reference.format == Format::Suffix {
            vm.upgrade_transact(&mut state, &mut manifest, false)
                .unwrap();
        }
        let current = Wire::from_state(Format::SignedHead, &state).unwrap();
        let tx = Transaction {
            tapos: current.tapos(reference.clock, 0).unwrap(),
            claims: Vec::new(),
            actions: vec![Action {
                sender: account!("bob"),
                service: account!("transact"),
                method: psibase::MethodNumber::from_name("getTransaction"),
                rawData: to_pssz(&()),
            }],
        };
        let (_, actions) = current.transaction(&tx, &[]).unwrap();
        let result = vm.transact(&mut state, &actions).unwrap();
        assert_eq!(result.rejected, None);
        assert_eq!(
            return_values(&result.rets, 1).unwrap(),
            vec![hx(to_pssz(&tx))]
        );
        let before = state.rows.clone();
        let replay = vm.transact(&mut state, &actions).unwrap();
        assert_eq!(replay.rejected.as_deref(), Some("duplicate transaction"));
        assert_eq!(state.rows, before);
    }
}
