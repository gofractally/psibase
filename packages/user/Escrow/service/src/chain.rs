//! `escrow_core::Chain` on the chain: the escrow's own tables, the
//! token service asked as the escrow, and the events.

use crate::tables::*;
use crate::{id_text, ui};
use escrow_core::{Account, Addr, Amount, Chain, Event, Look, Result, Ticket, Tid};
use event_wire::{Audience, Kind};
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::services::transact::Wrapper as Transact;
use psibase::{AccountNumber, ServiceWrapper, Table};

pub struct OnChain;

fn n(a: Account) -> AccountNumber {
    AccountNumber::new(a)
}

fn address(a: &Addr) -> Address {
    Address {
        trustee: n(a.trustee),
        beneficiary: n(a.beneficiary),
        kind: a.kind,
        tag: if a.tag == 0 {
            String::new()
        } else {
            id_text(a.tag)
        },
    }
}

fn row(t: &Ticket) -> TicketRow {
    TicketRow {
        id_hi: (t.id >> 64) as u64,
        id_lo: t.id as u64,
        token: t.token,
        buyer: n(t.buyer),
        seller: n(t.seller),
        agent: n(t.agent),
        expires: t.expires,
        window: t.window,
        released_at: t.released_at,
        disputed: t.disputed,
        proposer: n(t.proposer),
        to_seller: t.to_seller,
        to_buyer: t.to_buyer,
    }
}

pub fn ticket(r: &TicketRow) -> Ticket {
    Ticket {
        id: (u128::from(r.id_hi) << 64) | u128::from(r.id_lo),
        token: r.token,
        buyer: r.buyer.value,
        seller: r.seller.value,
        agent: r.agent.value,
        expires: r.expires,
        window: r.window,
        released_at: r.released_at,
        disputed: r.disputed,
        proposer: r.proposer.value,
        to_seller: r.to_seller,
        to_buyer: r.to_buyer,
    }
}

fn index(t: &Ticket) -> [ByPartyRow; 3] {
    t.parties().map(|account| ByPartyRow {
        account: n(account),
        id_hi: (t.id >> 64) as u64,
        id_lo: t.id as u64,
    })
}

fn stream(audience: &Audience, index: u8, data: &[u8]) {
    let packed = event_wire::pack(audience, index, data);
    unsafe { psibase::native_raw::emitEvent(Kind::Ui as u32, packed.as_ptr(), packed.len() as u32) }
}

impl Chain for OnChain {
    fn escrow(&self) -> Account {
        psibase::get_service().value
    }
    fn now(&self) -> u32 {
        // The block's header as `transact` gives it, of which one field
        // is read where it lies (as the token service does).
        let act = Transact::pack_from(psibase::get_service()).currentBlock();
        let header = psibase::call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<psibase::BlockHeader>::trusted(&header).time();
        let micros = i64::from_le_bytes(time.bytes()[..8].try_into().unwrap());
        (micros / 1_000_000) as u32
    }
    fn ticket(&self, id: u128) -> Option<Ticket> {
        TicketTable::new()
            .get_index_pk()
            .get(&((id >> 64) as u64, id as u64))
            .map(|r| ticket(&r))
    }
    fn put_ticket(&mut self, t: &Ticket, opened: bool) {
        TicketTable::new().put(&row(t)).unwrap();
        if opened {
            let table = ByPartyTable::with_mode(psibase::KvMode::Write);
            for entry in index(t) {
                table.put(&entry).unwrap();
            }
        }
    }
    fn remove_ticket(&mut self, t: &Ticket) {
        TicketTable::new().remove(&row(t));
        let table = ByPartyTable::with_mode(psibase::KvMode::Write);
        for entry in index(t) {
            table.remove(&entry);
        }
    }
    fn is_agent(&self, account: Account) -> bool {
        AgentTable::new().get_index_pk().get(&n(account)).is_some()
    }
    fn set_agent(&mut self, account: Account, description: Option<&str>) {
        let info = AgentInfoTable::with_mode(psibase::KvMode::Write);
        match description {
            Some(description) => {
                AgentTable::new()
                    .put(&AgentRow {
                        account: n(account),
                    })
                    .unwrap();
                info.put(&AgentInfoRow {
                    account: n(account),
                    description: description.to_string(),
                })
                .unwrap();
            }
            None => {
                AgentTable::new().remove(&AgentRow {
                    account: n(account),
                });
                info.remove(&AgentInfoRow {
                    account: n(account),
                    description: String::new(),
                });
            }
        }
    }
    fn emit(&mut self, event: Event) {
        match event {
            Event::Stepped {
                ticket: t,
                by,
                step,
                closed,
                memo,
                data,
            } => {
                let e = ui::Stepped {
                    ticket: id_text(t.id),
                    token: t.token,
                    buyer: n(t.buyer),
                    seller: n(t.seller),
                    agent: n(t.agent),
                    by: n(by),
                    step,
                    expires: t.expires,
                    disputed: t.disputed,
                    proposer: n(t.proposer),
                    prop_seller: t.to_seller,
                    prop_buyer: t.to_buyer,
                    closed,
                    memo,
                    data,
                };
                stream(&Audience::of(&t.readers()), ui::STEPPED, &psio::to_pssz(&e));
                crate::Wrapper::emit().history().stepped(
                    e.ticket,
                    e.token,
                    e.buyer,
                    e.seller,
                    e.agent,
                    e.by,
                    e.step,
                    e.expires,
                    e.disputed,
                    e.proposer,
                    e.prop_seller,
                    e.prop_buyer,
                    e.closed,
                    e.memo,
                    e.data,
                );
            }
            Event::Changed { ticket, readers } => {
                stream(
                    &Audience::of(&readers),
                    ui::CHANGED,
                    &psio::to_pssz(&id_text(ticket)),
                );
            }
            Event::AgentSet {
                agent,
                registered,
                description,
            } => {
                let e = ui::AgentSet {
                    agent: n(agent),
                    registered,
                    description,
                };
                stream(&Audience::Public, ui::AGENT_SET, &psio::to_pssz(&e));
                crate::Wrapper::emit()
                    .history()
                    .agentSet(e.agent, e.registered, e.description);
            }
        }
    }

    // The token service, as the escrow. A refusal there aborts the
    // transaction with the token service's own message.
    fn token_live(&mut self, token: Tid) -> bool {
        Tokens::call()
            .getToken(token)
            .is_some_and(|t| t.cancelled == 0)
    }
    fn accept(&mut self, token: Tid) -> Result<()> {
        Tokens::call().accept(token);
        Ok(())
    }
    fn look(&mut self, token: Tid, addr: &Addr) -> Result<Look> {
        let row = Tokens::call().getEscrow(token, address(addr));
        Ok(Look {
            amount: row.amount.value,
            terms: row.terms,
            exists: row.exists,
        })
    }
    fn transfer(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        data: &[u8],
        terms: u8,
    ) -> Result<()> {
        let memo = psibase::Memo::new(memo.to_string()).unwrap();
        Tokens::call().transfer(
            token,
            address(from),
            address(to),
            amount.into(),
            memo,
            data.to_vec(),
            0,
            terms,
        );
        Ok(())
    }
}
