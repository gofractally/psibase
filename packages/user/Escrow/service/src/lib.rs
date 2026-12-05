//! The escrow service (gofractally/psibase#2410, `../../DESIGN.md`). The
//! rules are in `escrow-core`; this is their binding to the chain: the
//! tables, the calls to the token service, and the events.
#![allow(non_snake_case)]

pub mod chain;
#[cfg(test)]
mod tests;

/// A ticket's id as text: the 32 hex digits of the tag of its addresses
/// in the token service.
pub fn id_text(id: u128) -> String {
    format!("{id:032x}")
}

pub fn id_value(text: &str) -> Option<u128> {
    if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(text, 16).ok().filter(|id| *id != 0)
}

/// The UI events' numbers (`event-wire`), and their data.
pub mod ui {
    /// A step that moved nothing: the packed [`Stepped`].
    pub const STEPPED: u8 = 0;
    /// A step moved funds: the packed ticket id (text). Ask again.
    pub const CHANGED: u8 = 1;
    /// An agent registered or left: the packed [`AgentSet`]. Public.
    pub const AGENT_SET: u8 = 2;

    use psibase::AccountNumber;

    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Stepped {
        pub ticket: String,
        pub token: u32,
        pub buyer: AccountNumber,
        pub seller: AccountNumber,
        pub agent: AccountNumber,
        pub by: AccountNumber,
        pub step: u8,
        pub expires: u32,
        pub disputed: bool,
        pub proposer: AccountNumber,
        pub prop_seller: u64,
        pub prop_buyer: u64,
        pub closed: bool,
        pub memo: String,
        pub data: Vec<u8>,
    }

    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct AgentSet {
        pub agent: AccountNumber,
        pub registered: bool,
        pub description: String,
    }
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// A TICKET: all that is stored of a deal. No amount (what is held
    /// is the token service's row), no memo, no history. Removed by the
    /// action that closes it.
    #[table(name = "TicketTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct TicketRow {
        pub id_hi: u64,
        pub id_lo: u64,
        pub token: u32,
        pub buyer: AccountNumber,
        pub seller: AccountNumber,
        pub agent: AccountNumber,
        pub expires: u32,
        pub disputed: bool,
        pub proposer: AccountNumber,
        pub to_seller: u64,
        pub to_buyer: u64,
    }
    impl TicketRow {
        #[primary_key]
        fn pk(&self) -> (u64, u64) {
            (self.id_hi, self.id_lo)
        }
    }

    /// A registered agent. Read by `open`.
    #[table(name = "AgentTable", index = 1)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct AgentRow {
        #[primary_key]
        pub account: AccountNumber,
    }

    /// DISPLAY, NOT OBJECTIVE STATE: what an agent says of itself. No
    /// action reads it.
    #[table(name = "AgentInfoTable", index = 2, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct AgentInfoRow {
        #[primary_key]
        pub account: AccountNumber,
        pub description: String,
    }

    /// A DISPLAY INDEX, NOT OBJECTIVE STATE: the open tickets of an
    /// account, whatever its part in them. Written at `open`, removed at
    /// closing, read by queries only.
    #[table(name = "ByPartyTable", index = 3, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct ByPartyRow {
        pub account: AccountNumber,
        pub id_hi: u64,
        pub id_lo: u64,
    }
    impl ByPartyRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u64, u64) {
            (self.account, self.id_hi, self.id_lo)
        }
    }
}

#[psibase::service(name = "escrow", tables = "tables")]
pub mod service {
    use crate::chain::OnChain;
    use crate::id_value;
    use escrow_core::{execute, Action};
    use psibase::services::token_types::Quantity;
    use psibase::*;

    fn run(action: Action) {
        if let Err(error) = execute(&mut OnChain, get_sender().value, &action) {
            abort_message(error.message());
        }
    }

    fn id(ticket: &str) -> u128 {
        match id_value(ticket) {
            Some(id) => id,
            None => abort_message("no such ticket"),
        }
    }

    /// Makes a token usable here: the escrow accepts it and offers its
    /// two kinds of address in the token service. Anyone; repeatable.
    #[action]
    fn enable(token_id: u32) {
        run(Action::Enable { token: token_id });
    }

    /// The sender becomes an agent buyers may name. `description`: at
    /// most 80 bytes.
    #[action]
    fn register(description: String) {
        run(Action::Register { description });
    }

    #[action]
    fn unregister() {
        run(Action::Unregister);
    }

    /// The sender, a buyer, records a deal with `seller` under `agent`.
    /// It moves nothing: the buyer's own transfer into `{escrow, seller,
    /// 16, ticket}` follows in the same transaction, stating the terms 5.
    /// The ticket's id is the first 16 bytes of sha256(agent, buyer,
    /// seller, token, nonce), little-endian. `expires_in`: seconds until
    /// the seller may claim; 0 for 14 days.
    #[action]
    fn open(agent: AccountNumber, seller: AccountNumber, token_id: u32, nonce: u64, expires_in: u32, memo: Memo, data: Vec<u8>) {
        run(Action::Open { agent: agent.value, seller: seller.value, token: token_id, nonce, expires_in, memo: memo.to_string(), data });
    }

    /// The buyer pays the seller `amount` of what is held; 0 for all.
    #[action]
    fn release(ticket: String, amount: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Release { ticket: id(&ticket), amount: amount.value, memo: memo.to_string(), data });
    }

    /// The seller pays the buyer back `amount`; 0 for all.
    #[action]
    fn refund(ticket: String, amount: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Refund { ticket: id(&ticket), amount: amount.value, memo: memo.to_string(), data });
    }

    /// The buyer (before the expiry) or the seller asks the agent in.
    #[action]
    fn dispute(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Dispute { ticket: id(&ticket), memo: memo.to_string(), data });
    }

    /// The agent divides all that is held of a disputed ticket.
    #[action]
    fn resolve(ticket: String, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Resolve { ticket: id(&ticket), to_seller: to_seller.value, to_buyer: to_buyer.value, memo: memo.to_string(), data });
    }

    /// The buyer or the seller proposes a division of what is held.
    #[action]
    fn propose(ticket: String, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Propose { ticket: id(&ticket), to_seller: to_seller.value, to_buyer: to_buyer.value, memo: memo.to_string(), data });
    }

    /// The proposer takes its proposal back.
    #[action]
    fn withdraw(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Withdraw { ticket: id(&ticket), memo: memo.to_string(), data });
    }

    /// The other party accepts the proposal, naming its parts.
    #[action]
    fn accept(ticket: String, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Accept { ticket: id(&ticket), to_seller: to_seller.value, to_buyer: to_buyer.value, memo: memo.to_string(), data });
    }

    /// The seller takes what is held, after the expiry, unless disputed.
    #[action]
    fn claim(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Claim { ticket: id(&ticket), memo: memo.to_string(), data });
    }

    /// Closes a ticket whose token is cancelled or gone. A party or the agent.
    #[action]
    fn abandon(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Abandon { ticket: id(&ticket), memo: memo.to_string(), data });
    }

    /// Pays what is at `{escrow, beneficiary, 16, tag}` and no ticket
    /// covers to `{escrow, beneficiary, 17, tag}`. Anyone.
    #[action]
    fn sweepStray(token_id: u32, beneficiary: AccountNumber, tag: String) {
        run(Action::SweepStray { token: token_id, beneficiary: beneficiary.value, tag: id_value(&tag).unwrap_or(0) });
    }

    /// THE HISTORY EVENT OF A STEP THAT MOVED NOTHING (opening, a
    /// dispute, a proposal, its withdrawal, abandoning, a closing with
    /// nothing held). The ticket's fields are the ticket after the step.
    /// A step that moves funds has no event here: its record is the token
    /// service's transfer, with the escrow's envelope in its data.
    #[event(history)]
    pub fn stepped(
        ticket: String,
        token_id: u32,
        buyer: AccountNumber,
        seller: AccountNumber,
        agent: AccountNumber,
        by: AccountNumber,
        step: u8,
        expires: u32,
        disputed: bool,
        proposer: AccountNumber,
        prop_seller: u64,
        prop_buyer: u64,
        closed: bool,
        memo: String,
        data: Vec<u8>,
    ) {
    }

    /// An agent registered (with what it says of itself) or left.
    #[event(history)]
    pub fn agentSet(agent: AccountNumber, registered: bool, description: String) {}
}
