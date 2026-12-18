//! The escrow service (gofractally/psibase#2410, `../../DESIGN.md`). The
//! rules are in `escrow-core`; this is their binding to the chain: the
//! tables, the calls to the token service, and the events.
#![allow(non_snake_case)]

pub mod chain;
#[cfg(test)]
mod tests;

/// The UI events' numbers (`event-wire`), and their data.
pub mod ui {
    /// A step that moved nothing: the packed [`Stepped`].
    pub const STEPPED: u8 = 0;
    /// A step moved funds: the packed ticket number (`u64`). Ask again.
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
        /// The ticket's number.
        pub ticket: u64,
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
        /// THE TICKET'S NUMBER: the escrow's count at its opening
        /// (`CountRow`), never 0, never given twice. It is the tag of the
        /// ticket's addresses in the token service, `{escrow, seller, 16,
        /// id}` and `{escrow, party, 17, id}`.
        #[primary_key]
        pub id: u64,
        pub token: u32,
        /// The buyer, who is who created the ticket: only a buyer opens.
        pub buyer: AccountNumber,
        /// The creator's seed: the tag of `{buyer, escrow, 16, seed}`,
        /// which the opening pulled from, and what the creator finds its
        /// ticket by where it could not read the opening's answer
        /// (`BySeedTable`). Not unique, not part of the number.
        pub seed: u32,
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
        pub id: u64,
    }
    impl ByPartyRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u64) {
            (self.account, self.id)
        }
    }

    /// THE ESCROW'S COUNT of the tickets it ever opened; a new ticket's
    /// number is the count after its opening (`escrow_core`'s
    /// `take_number`, which says what replaces it:
    /// gofractally/psibase#2580). One row, read and written by `open`
    /// and by nothing else. (The escrow had no row that an opening
    /// already wrote and that could carry it: the newest ticket's key
    /// cannot, because a ticket's row is removed when it closes and its
    /// number must not be given again.)
    #[table(name = "CountTable", index = 4)]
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
    pub struct CountRow {
        pub count: u64,
    }
    impl CountRow {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A DISPLAY INDEX, NOT OBJECTIVE STATE: the open tickets an account
    /// created, by the seed it opened them under. How a buyer's page
    /// finds the ticket it just opened, whose number the escrow made
    /// (the query `opened`). Written at `open`, removed at closing, read
    /// by queries only. Several tickets of one creator may have one seed.
    #[table(name = "BySeedTable", index = 5, db = "WriteOnly")]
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
    pub struct BySeedRow {
        pub creator: AccountNumber,
        pub seed: u32,
        pub id: u64,
    }
    impl BySeedRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, u64) {
            (self.creator, self.seed, self.id)
        }
    }
}

#[psibase::service(name = "escrow", tables = "tables")]
pub mod service {
    use crate::chain::OnChain;
    use escrow_core::{execute, Action};
    use psibase::services::token_types::Quantity;
    use psibase::*;

    fn run(action: Action) {
        if let Err(error) = execute(&mut OnChain, get_sender().value, &action) {
            abort_message(error.message());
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
    /// (the tag is the seed; no tag for seed 0), which the sender funded
    /// by its own transfer in the same transaction, into `{escrow,
    /// seller, 16, ticket}`, which only the escrow withdraws.
    ///
    /// ANSWERS THE TICKET'S NUMBER, which the escrow counts: never 0,
    /// never given twice, and the tag of the ticket's addresses. A
    /// service that opens a deal reads it from this answer, in the same
    /// transaction. `seed` is the sender's choice and is kept in the
    /// ticket: a page, which cannot read the answer, finds its ticket by
    /// its account and the seed (the query `opened`). `term`:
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
    ) -> u64 {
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
            Ok(Some(id)) => id,
            Ok(None) => abort_message("no such ticket"),
            Err(error) => abort_message(error.message()),
        }
    }

    /// The buyer releases `amount` of what is held to the seller (into
    /// `{escrow, seller, 17, ticket}`, which the seller collects); 0 for all.
    #[action]
    fn release(ticket: u64, amount: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Release {
            ticket,
            amount: amount.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The seller pays the buyer back `amount`; 0 for all.
    #[action]
    fn refund(ticket: u64, amount: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Refund {
            ticket,
            amount: amount.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The buyer (before the expiry) or the seller asks the agent in.
    #[action]
    fn dispute(ticket: u64, memo: Memo, data: Vec<u8>) {
        run(Action::Dispute {
            ticket,
            memo: memo.to_string(),
            data,
        });
    }

    /// The agent divides all that is held of a disputed ticket.
    #[action]
    fn resolve(ticket: u64, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Resolve {
            ticket,
            to_seller: to_seller.value,
            to_buyer: to_buyer.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The buyer or the seller proposes a division of what is held.
    #[action]
    fn propose(ticket: u64, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Propose {
            ticket,
            to_seller: to_seller.value,
            to_buyer: to_buyer.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The proposer takes its proposal back.
    #[action]
    fn withdraw(ticket: u64, memo: Memo, data: Vec<u8>) {
        run(Action::Withdraw {
            ticket,
            memo: memo.to_string(),
            data,
        });
    }

    /// The other party accepts the proposal, naming its parts.
    #[action]
    fn accept(ticket: u64, to_seller: Quantity, to_buyer: Quantity, memo: Memo, data: Vec<u8>) {
        run(Action::Accept {
            ticket,
            to_seller: to_seller.value,
            to_buyer: to_buyer.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// The seller takes what is held, after the expiry, unless disputed.
    #[action]
    fn claim(ticket: u64, memo: Memo, data: Vec<u8>) {
        run(Action::Claim {
            ticket,
            memo: memo.to_string(),
            data,
        });
    }

    /// Closes a ticket whose token is cancelled or gone. A party or the agent.
    #[action]
    fn abandon(ticket: u64, memo: Memo, data: Vec<u8>) {
        run(Action::Abandon {
            ticket,
            memo: memo.to_string(),
            data,
        });
    }

    /// The buyer takes back what was released to the seller and the
    /// seller has not collected within the ticket's term since the last
    /// release. The only way the escrow ever takes from a released row.
    #[action]
    fn reclaim(ticket: u64, memo: Memo, data: Vec<u8>) {
        run(Action::Reclaim {
            ticket,
            memo: memo.to_string(),
            data,
        });
    }

    /// Removes a ticket of which nothing is held and nothing released to
    /// the seller is uncollected. Anyone.
    #[action]
    fn finish(ticket: u64) {
        run(Action::Finish { ticket });
    }

    /// THE HISTORY EVENT OF A STEP THAT MOVED NOTHING (a dispute, a
    /// proposal, its withdrawal, finishing, abandoning). The ticket's fields are the ticket after the step.
    /// A step that moves funds has no event here: its record is the token
    /// service's transfer, with the escrow's envelope in its data.
    ///
    /// `ticket` IS SIGNED: the ticket's number, its 64 bits written as an
    /// `i64` (a reader takes the number back with `as u64`), as the token
    /// service writes a tag in its stored transfers. The stored history
    /// is read through SQLite, which has no unsigned 64-bit number, and a
    /// ticket's history is sought by this column.
    ///
    /// `seq` IS THE STEP'S PLACE IN HISTORY: one number of the chain's
    /// sequence (`psibase::get_sequence`), taken when the event is
    /// emitted, written signed as `ticket` is. The token service numbers
    /// its transfers from the same sequence, so a ticket's transfers and
    /// its steps that moved nothing are put in one order by their numbers.
    #[event(history)]
    #[allow(clippy::too_many_arguments)]
    pub fn stepped(
        ticket: i64,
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
        seq: i64,
    ) {
    }

    /// An agent registered (with what it says of itself) or left.
    #[event(history)]
    pub fn agentSet(agent: AccountNumber, registered: bool, description: String) {}
}
