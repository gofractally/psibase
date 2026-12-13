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

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct TicketRow {
        pub id_hi: u64,
        pub id_lo: u64,
        pub token: u32,
        pub buyer: AccountNumber,
        pub seller: AccountNumber,
        pub agent: AccountNumber,
        pub expires: u32,
        /// The seller's time to collect, from `released_at` (0: nothing released yet).
        pub window: u32,
        pub released_at: u32,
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
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AgentRow {
        #[primary_key]
        pub account: AccountNumber,
    }

    /// DISPLAY, NOT OBJECTIVE STATE: what an agent says of itself. No
    /// action reads it.
    #[table(name = "AgentInfoTable", index = 2, db = "WriteOnly")]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AgentInfoRow {
        #[primary_key]
        pub account: AccountNumber,
        pub description: String,
    }

    /// A DISPLAY INDEX, NOT OBJECTIVE STATE: the open tickets of an
    /// account, whatever its part in them. Written at `open`, removed at
    /// closing, read by queries only.
    #[table(name = "ByPartyTable", index = 3, db = "WriteOnly")]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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

    /// The sender, a buyer, opens a deal with `seller` under `agent`:
    /// the escrow pulls `amount` out of `{sender, escrow, 16, seed}`
    /// (the tag is the seed as a number: 32 hex digits, zero-padded; no
    /// tag for seed 0), which the sender funded by its own transfer in
    /// the same transaction, into `{escrow, seller, 16, ticket}`, which
    /// only the escrow withdraws.
    ///
    /// ANSWERS THE TICKET'S ID, which the escrow makes: 32 hex digits, 8
    /// of the block's time in seconds, 16 of the sender's account
    /// number, 8 of `seed`. `seed` is the sender's choice; two openings
    /// by one account in one second need different seeds. `term`:
    /// seconds until the seller may claim what is held, and the time the
    /// seller has to collect what is released to it; 0 for 14 days.
    #[action]
    fn open(
        seed: u32,
        agent: AccountNumber,
        seller: AccountNumber,
        token_id: u32,
        amount: Quantity,
        term: u32,
        memo: Memo,
        data: Vec<u8>,
    ) -> String {
        let action = Action::Open {
            seed,
            agent: agent.value,
            seller: seller.value,
            token: token_id,
            amount: amount.value,
            term,
            memo: memo.to_string(),
            data,
        };
        match execute(&mut OnChain, get_sender().value, &action) {
            Ok(Some(id)) => crate::id_text(id),
            Ok(None) => abort_message("no such ticket"),
            Err(error) => abort_message(error.message()),
        }
    }

    /// The buyer releases `amount` of what is held to the seller (into
    /// `{escrow, seller, 17, ticket}`, which the seller collects); 0 for all.
    #[action]
    fn release(ticket: String, amount: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Release {
            ticket: id(&ticket),
            amount: amount.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The seller pays the buyer back `amount`; 0 for all.
    #[action]
    fn refund(ticket: String, amount: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Refund {
            ticket: id(&ticket),
            amount: amount.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The buyer (before the expiry) or the seller asks the agent in.
    #[action]
    fn dispute(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Dispute {
            ticket: id(&ticket),
            memo: memo.to_string(),
            data,
        });
    }

    /// The agent divides all that is held of a disputed ticket.
    #[action]
    fn resolve(ticket: String, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Resolve {
            ticket: id(&ticket),
            to_seller: to_seller.value,
            to_buyer: to_buyer.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The buyer or the seller proposes a division of what is held.
    #[action]
    fn propose(ticket: String, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Propose {
            ticket: id(&ticket),
            to_seller: to_seller.value,
            to_buyer: to_buyer.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The proposer takes its proposal back.
    #[action]
    fn withdraw(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Withdraw {
            ticket: id(&ticket),
            memo: memo.to_string(),
            data,
        });
    }

    /// The other party accepts the proposal, naming its parts.
    #[action]
    fn accept(ticket: String, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Accept {
            ticket: id(&ticket),
            to_seller: to_seller.value,
            to_buyer: to_buyer.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The seller takes what is held, after the expiry, unless disputed.
    #[action]
    fn claim(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Claim {
            ticket: id(&ticket),
            memo: memo.to_string(),
            data,
        });
    }

    /// Closes a ticket whose token is cancelled or gone. A party or the agent.
    #[action]
    fn abandon(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Abandon {
            ticket: id(&ticket),
            memo: memo.to_string(),
            data,
        });
    }

    /// The buyer takes back what was released to the seller and the
    /// seller has not collected within the ticket's term since the last
    /// release. The only way the escrow ever takes from a released row.
    #[action]
    fn reclaim(ticket: String, memo: Memo, data: Vec<u8>) {
        run(Action::Reclaim {
            ticket: id(&ticket),
            memo: memo.to_string(),
            data,
        });
    }

    /// Removes a ticket of which nothing is held and nothing released to
    /// the seller is uncollected. Anyone.
    #[action]
    fn finish(ticket: String) {
        run(Action::Finish {
            ticket: id(&ticket),
        });
    }

    /// THE HISTORY EVENT OF A STEP THAT MOVED NOTHING (a dispute, a
    /// proposal, its withdrawal, finishing, abandoning). The ticket's fields are the ticket after the step.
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
