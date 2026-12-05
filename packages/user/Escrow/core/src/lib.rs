//! The escrow of gofractally/psibase#2410 (`../DESIGN.md`): its state
//! machine, written against a trait so that the same code runs on chain
//! and in native tests over tokens2's real rule (`tokens2-core`'s model).
//!
//! The escrow keeps NO amount. What a ticket holds is what the token
//! ledger has at `{escrow, seller, HELD, ticket}`, read when a step needs
//! it; every payout is a transfer from there to `{escrow, party, PAYOUT,
//! ticket}`, which only the party can withdraw.

pub mod envelope;
#[cfg(test)]
mod tests;

pub use tokens2_core::ledger::Addr;
pub use tokens2_core::{Account, Amount, Tid};

/// The escrow's two kinds of address in the token ledger.
/// HELD: what a buyer paid in, for the seller. Only the escrow withdraws.
pub const KIND_HELD: u8 = tokens2_core::kind::FIRST_FREE;
/// PAYOUT: what was paid out to a party. Only that party withdraws.
pub const KIND_PAYOUT: u8 = tokens2_core::kind::FIRST_FREE + 1;
/// The terms the escrow offers for each, fixed when a row opens.
pub const TERMS_HELD: u8 = tokens2_core::terms::TRUSTEE_WITHDRAWS | tokens2_core::terms::ANYONE_DEPOSITS;
pub const TERMS_PAYOUT: u8 = tokens2_core::terms::BENEFICIARY_WITHDRAWS;

/// The token ledger's limit for a memo, and what is left of its limit for
/// `data` once the escrow's envelope is around it.
pub const MAX_MEMO: usize = tokens2_core::MAX_MEMO;
pub const MAX_USER_DATA: usize = 200;
/// The longest description of an agent, in bytes.
pub const MAX_DESCRIPTION: usize = 80;

/// The expiry a buyer gets by asking for none, and the longest.
pub const DEFAULT_EXPIRY: u32 = 14 * 24 * 3600;
pub const MAX_EXPIRY: u32 = 365 * 24 * 3600;

/// The steps of a ticket, as events and envelopes number them.
pub mod step {
    pub const OPEN: u8 = 1;
    pub const RELEASE: u8 = 2;
    pub const REFUND: u8 = 3;
    pub const DISPUTE: u8 = 4;
    pub const RESOLVE: u8 = 5;
    pub const PROPOSE: u8 = 6;
    pub const WITHDRAW: u8 = 7;
    pub const ACCEPT: u8 = 8;
    pub const CLAIM: u8 = 9;
    pub const ABANDON: u8 = 10;
    pub const STRAY: u8 = 11;
}

/// A ticket: all the escrow stores of a deal. No amount, no memo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    /// Its id, which is the tag of its addresses in the token ledger.
    pub id: u128,
    pub token: Tid,
    pub buyer: Account,
    pub seller: Account,
    pub agent: Account,
    /// The time (seconds) from which the seller may claim.
    pub expires: u32,
    pub disputed: bool,
    /// The pending settlement: who proposed it (0: none) and its parts.
    pub proposer: Account,
    pub to_seller: Amount,
    pub to_buyer: Amount,
}

impl Ticket {
    pub fn held(&self, escrow: Account) -> Addr {
        Addr::tagged(escrow, self.seller, KIND_HELD, self.id)
    }
    pub fn payout(&self, escrow: Account, party: Account) -> Addr {
        Addr::tagged(escrow, party, KIND_PAYOUT, self.id)
    }
    pub fn parties(&self) -> [Account; 3] {
        [self.buyer, self.seller, self.agent]
    }
    /// Who reads an event of the ticket as it is now: the buyer and the
    /// seller always; THE AGENT ONLY ONCE THE TICKET IS DISPUTED (the
    /// owner: "the EA gets all events related to a dispute").
    pub fn readers(&self) -> Vec<Account> {
        if self.disputed {
            vec![self.buyer, self.seller, self.agent]
        } else {
            vec![self.buyer, self.seller]
        }
    }
}

/// What a ticket's id is made from: the first 16 bytes of the sha-256 of
/// this, little-endian (and never 0, which is "no tag").
pub fn id_material(agent: Account, buyer: Account, seller: Account, token: Tid, nonce: u64) -> [u8; 36] {
    let mut m = [0u8; 36];
    m[0..8].copy_from_slice(&agent.to_le_bytes());
    m[8..16].copy_from_slice(&buyer.to_le_bytes());
    m[16..24].copy_from_slice(&seller.to_le_bytes());
    m[24..28].copy_from_slice(&token.to_le_bytes());
    m[28..36].copy_from_slice(&nonce.to_le_bytes());
    m
}

pub fn id_of(sha256: &[u8; 32]) -> u128 {
    u128::from_le_bytes(sha256[..16].try_into().unwrap()).max(1)
}

/// Whether a token can still move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenState {
    Live,
    /// Cancelled by its issuer, or its record already swept.
    Dead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The token ledger refused: its own reason.
    Token(tokens2_core::Error),
    NoTicket,
    TicketExists,
    NotAgent,
    AlreadyAgent,
    SameParty,
    BadExpiry,
    NotBuyer,
    NotSeller,
    NotParty,
    NotTheAgent,
    MoreThanHeld,
    Disputed,
    NotDisputed,
    Expired,
    NotExpired,
    PartsDiffer,
    NoProposal,
    NotProposer,
    OwnProposal,
    ProposalDiffers,
    TokenLive,
    NotStray,
    NothingThere,
    MemoTooLong,
    DataTooLong,
    DescriptionTooLong,
}

impl Error {
    /// Short and fixed.
    pub const fn message(self) -> &'static str {
        match self {
            Error::Token(e) => e.message(),
            Error::NoTicket => "no such ticket",
            Error::TicketExists => "this ticket exists",
            Error::NotAgent => "not a registered agent",
            Error::AlreadyAgent => "already registered",
            Error::SameParty => "buyer, seller and agent must be three accounts",
            Error::BadExpiry => "the expiry is too long",
            Error::NotBuyer => "only the buyer may do this",
            Error::NotSeller => "only the seller may do this",
            Error::NotParty => "only the buyer or the seller may do this",
            Error::NotTheAgent => "only the ticket's agent may do this",
            Error::MoreThanHeld => "more than is held",
            Error::Disputed => "the ticket is disputed",
            Error::NotDisputed => "the ticket is not disputed",
            Error::Expired => "the ticket has expired",
            Error::NotExpired => "the ticket has not expired",
            Error::PartsDiffer => "the parts must add up to what is held",
            Error::NoProposal => "no settlement is proposed",
            Error::NotProposer => "only its proposer withdraws a settlement",
            Error::OwnProposal => "the other party accepts a settlement",
            Error::ProposalDiffers => "this is not the settlement proposed",
            Error::TokenLive => "the token is not cancelled",
            Error::NotStray => "a ticket holds these funds",
            Error::NothingThere => "nothing is held there",
            Error::MemoTooLong => "memo is too long",
            Error::DataTooLong => "data is too long",
            Error::DescriptionTooLong => "description is too long",
        }
    }
}

pub type Result<T> = core::result::Result<T, Error>;

/// The escrow's own events. A step that moves funds has none but
/// `Changed`: its record is the token ledger's transfer, with the
/// envelope in its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// HISTORY and UI, to the ticket's readers (`Ticket::readers` of the
    /// ticket after the step): a step that moved nothing.
    Stepped { ticket: Ticket, by: Account, step: u8, closed: bool, memo: String, data: Vec<u8> },
    /// UI only, to the ticket's readers: a step moved funds; the
    /// token ledger's transfer is its record.
    Changed { ticket: u128, readers: Vec<Account> },
    /// HISTORY and UI, public.
    AgentSet { agent: Account, registered: bool, description: String },
}

/// What the state machine needs: the escrow's own rows, the clock, and
/// the token ledger as the escrow's own account sees it.
pub trait Chain {
    /// The escrow's own account.
    fn escrow(&self) -> Account;
    fn now(&self) -> u32;
    fn sha256(&self, bytes: &[u8]) -> [u8; 32];

    fn ticket(&self, id: u128) -> Option<Ticket>;
    /// `opened`: the ticket is new (its display index is written).
    fn put_ticket(&mut self, ticket: &Ticket, opened: bool);
    /// Removes the ticket and its display index.
    fn remove_ticket(&mut self, ticket: &Ticket);
    fn is_agent(&self, account: Account) -> bool;
    /// `Some`: registers, with the description (which is display only).
    fn set_agent(&mut self, account: Account, description: Option<&str>);
    fn emit(&mut self, event: Event);

    // The token ledger, as the escrow.
    fn accept(&mut self, token: Tid) -> Result<()>;
    fn set_offer(&mut self, token: Tid, kind: u8, terms: u8) -> Result<()>;
    /// What is at an address the escrow is the trustee of.
    fn held(&mut self, token: Tid, addr: &Addr) -> Result<Amount>;
    fn transfer(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, memo: &str, data: &[u8]) -> Result<()>;
    fn token_state(&mut self, token: Tid) -> TokenState;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Makes a token usable: the escrow accepts it and offers its two
    /// kinds. Anyone; idempotent.
    Enable { token: Tid },
    Register { description: String },
    Unregister,
    /// The buyer records a deal. Moves nothing: the buyer's own transfer
    /// into the HELD address follows in the same transaction.
    /// `expires_in`: seconds; 0 for the default.
    Open { agent: Account, seller: Account, token: Tid, nonce: u64, expires_in: u32, memo: String, data: Vec<u8> },
    /// The buyer pays the seller `amount` of what is held; 0 for all.
    Release { ticket: u128, amount: Amount, memo: String, data: Vec<u8> },
    /// The seller pays the buyer back `amount`; 0 for all.
    Refund { ticket: u128, amount: Amount, memo: String, data: Vec<u8> },
    Dispute { ticket: u128, memo: String, data: Vec<u8> },
    /// The agent divides what is held of a disputed ticket.
    Resolve { ticket: u128, to_seller: Amount, to_buyer: Amount, memo: String, data: Vec<u8> },
    Propose { ticket: u128, to_seller: Amount, to_buyer: Amount, memo: String, data: Vec<u8> },
    Withdraw { ticket: u128, memo: String, data: Vec<u8> },
    Accept { ticket: u128, to_seller: Amount, to_buyer: Amount, memo: String, data: Vec<u8> },
    /// The seller takes what is held after the expiry.
    Claim { ticket: u128, memo: String, data: Vec<u8> },
    /// Closes a ticket whose token is cancelled or gone.
    Abandon { ticket: u128, memo: String, data: Vec<u8> },
    /// Pays funds at a HELD address no ticket covers to the beneficiary
    /// the address names.
    SweepStray { token: Tid, beneficiary: Account, tag: u128 },
}

fn require(ok: bool, error: Error) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(error)
    }
}

fn bounded(memo: &str, data: &[u8]) -> Result<()> {
    require(memo.len() <= MAX_MEMO, Error::MemoTooLong)?;
    require(data.len() <= MAX_USER_DATA, Error::DataTooLong)
}

/// The words of one step: who acts, and what they say.
struct Said<'a> {
    by: Account,
    step: u8,
    memo: &'a str,
    data: &'a [u8],
}

/// A step that moved nothing: the escrow's own event.
fn stepped<C: Chain>(c: &mut C, t: &Ticket, said: &Said, closed: bool) {
    c.emit(Event::Stepped {
        ticket: t.clone(),
        by: said.by,
        step: said.step,
        closed,
        memo: said.memo.to_string(),
        data: said.data.to_vec(),
    });
}

/// ONE MOVEMENT out of the ticket's HELD address to a party's PAYOUT
/// address, with the step's envelope as the transfer's data.
fn pay<C: Chain>(c: &mut C, t: &Ticket, to: Account, amount: Amount, left: Amount, closes: bool, said: &Said) -> Result<()> {
    let data = envelope::pack(&envelope::Envelope {
        step: said.step,
        closed: closes,
        disputed: t.disputed,
        by: said.by,
        held: left,
        data: said.data.to_vec(),
    });
    let escrow = c.escrow();
    c.transfer(t.token, &t.held(escrow), &t.payout(escrow, to), amount, said.memo, &data)
}

/// Pays `amount` of the `held` to one party; closes the ticket when
/// that is all of it (or nothing is held and all was asked).
fn pay_one<C: Chain>(c: &mut C, t: &Ticket, to: Account, amount: Amount, said: &Said) -> Result<()> {
    let escrow = c.escrow();
    let held = c.held(t.token, &t.held(escrow))?;
    let amount = if amount == 0 { held } else { amount };
    require(amount <= held, Error::MoreThanHeld)?;
    if held == 0 {
        // Nothing to move: the ticket closes by the escrow's own event.
        c.remove_ticket(t);
        stepped(c, t, said, true);
        return Ok(());
    }
    let closes = amount == held;
    pay(c, t, to, amount, held - amount, closes, said)?;
    if closes {
        c.remove_ticket(t);
    }
    c.emit(Event::Changed { ticket: t.id, readers: t.readers() });
    Ok(())
}

/// Divides ALL that is held between the seller and the buyer, and closes.
fn split<C: Chain>(c: &mut C, t: &Ticket, to_seller: Amount, to_buyer: Amount, said: &Said) -> Result<()> {
    let escrow = c.escrow();
    let held = c.held(t.token, &t.held(escrow))?;
    require(to_seller.checked_add(to_buyer) == Some(held), Error::PartsDiffer)?;
    c.remove_ticket(t);
    if held == 0 {
        stepped(c, t, said, true);
        return Ok(());
    }
    if to_seller > 0 {
        pay(c, t, t.seller, to_seller, to_buyer, to_buyer == 0, said)?;
    }
    if to_buyer > 0 {
        // What is left is read again: a token whose issuer delivers
        // otherwise than was asked must not make this payment fail.
        let left = if to_seller > 0 { c.held(t.token, &t.held(escrow))? } else { to_buyer };
        if left > 0 {
            pay(c, t, t.buyer, left, 0, true, said)?;
        }
    }
    c.emit(Event::Changed { ticket: t.id, readers: t.readers() });
    Ok(())
}

/// Runs one action as `sender`. On `Err` everything the chain was told
/// is discarded: on chain the transaction aborts.
pub fn execute<C: Chain>(c: &mut C, sender: Account, action: &Action) -> Result<()> {
    let get = |c: &C, id: u128| c.ticket(id).ok_or(Error::NoTicket);
    match action {
        Action::Enable { token } => {
            c.accept(*token)?;
            c.set_offer(*token, KIND_HELD, TERMS_HELD)?;
            c.set_offer(*token, KIND_PAYOUT, TERMS_PAYOUT)
        }
        Action::Register { description } => {
            require(description.len() <= MAX_DESCRIPTION, Error::DescriptionTooLong)?;
            require(!c.is_agent(sender), Error::AlreadyAgent)?;
            c.set_agent(sender, Some(description));
            c.emit(Event::AgentSet { agent: sender, registered: true, description: description.clone() });
            Ok(())
        }
        Action::Unregister => {
            require(c.is_agent(sender), Error::NotAgent)?;
            c.set_agent(sender, None);
            c.emit(Event::AgentSet { agent: sender, registered: false, description: String::new() });
            Ok(())
        }
        Action::Open { agent, seller, token, nonce, expires_in, memo, data } => {
            bounded(memo, data)?;
            require(sender != *seller && sender != *agent && seller != agent, Error::SameParty)?;
            require(*expires_in <= MAX_EXPIRY, Error::BadExpiry)?;
            require(c.is_agent(*agent), Error::NotAgent)?;
            let id = id_of(&c.sha256(&id_material(*agent, sender, *seller, *token, *nonce)));
            require(c.ticket(id).is_none(), Error::TicketExists)?;
            let t = Ticket {
                id,
                token: *token,
                buyer: sender,
                seller: *seller,
                agent: *agent,
                expires: c.now().saturating_add(if *expires_in == 0 { DEFAULT_EXPIRY } else { *expires_in }),
                disputed: false,
                proposer: 0,
                to_seller: 0,
                to_buyer: 0,
            };
            c.put_ticket(&t, true);
            stepped(c, &t, &Said { by: sender, step: step::OPEN, memo, data }, false);
            Ok(())
        }
        Action::Release { ticket, amount, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.buyer, Error::NotBuyer)?;
            pay_one(c, &t, t.seller, *amount, &Said { by: sender, step: step::RELEASE, memo, data })
        }
        Action::Refund { ticket, amount, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.seller, Error::NotSeller)?;
            pay_one(c, &t, t.buyer, *amount, &Said { by: sender, step: step::REFUND, memo, data })
        }
        Action::Dispute { ticket, memo, data } => {
            bounded(memo, data)?;
            let mut t = get(c, *ticket)?;
            require(sender == t.buyer || sender == t.seller, Error::NotParty)?;
            require(!t.disputed, Error::Disputed)?;
            // The buyer's dispute is what stops the seller's claim: it
            // must come before the expiry.
            require(sender == t.seller || c.now() < t.expires, Error::Expired)?;
            t.disputed = true;
            c.put_ticket(&t, false);
            stepped(c, &t, &Said { by: sender, step: step::DISPUTE, memo, data }, false);
            Ok(())
        }
        Action::Resolve { ticket, to_seller, to_buyer, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.agent, Error::NotTheAgent)?;
            require(t.disputed, Error::NotDisputed)?;
            split(c, &t, *to_seller, *to_buyer, &Said { by: sender, step: step::RESOLVE, memo, data })
        }
        Action::Propose { ticket, to_seller, to_buyer, memo, data } => {
            bounded(memo, data)?;
            let mut t = get(c, *ticket)?;
            require(sender == t.buyer || sender == t.seller, Error::NotParty)?;
            t.proposer = sender;
            t.to_seller = *to_seller;
            t.to_buyer = *to_buyer;
            c.put_ticket(&t, false);
            stepped(c, &t, &Said { by: sender, step: step::PROPOSE, memo, data }, false);
            Ok(())
        }
        Action::Withdraw { ticket, memo, data } => {
            bounded(memo, data)?;
            let mut t = get(c, *ticket)?;
            require(t.proposer != 0, Error::NoProposal)?;
            require(sender == t.proposer, Error::NotProposer)?;
            t.proposer = 0;
            t.to_seller = 0;
            t.to_buyer = 0;
            c.put_ticket(&t, false);
            stepped(c, &t, &Said { by: sender, step: step::WITHDRAW, memo, data }, false);
            Ok(())
        }
        Action::Accept { ticket, to_seller, to_buyer, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.buyer || sender == t.seller, Error::NotParty)?;
            require(t.proposer != 0, Error::NoProposal)?;
            require(sender != t.proposer, Error::OwnProposal)?;
            require(t.to_seller == *to_seller && t.to_buyer == *to_buyer, Error::ProposalDiffers)?;
            split(c, &t, *to_seller, *to_buyer, &Said { by: sender, step: step::ACCEPT, memo, data })
        }
        Action::Claim { ticket, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.seller, Error::NotSeller)?;
            require(!t.disputed, Error::Disputed)?;
            require(c.now() >= t.expires, Error::NotExpired)?;
            pay_one(c, &t, t.seller, 0, &Said { by: sender, step: step::CLAIM, memo, data })
        }
        Action::Abandon { ticket, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(t.parties().contains(&sender), Error::NotParty)?;
            require(c.token_state(t.token) == TokenState::Dead, Error::TokenLive)?;
            c.remove_ticket(&t);
            stepped(c, &t, &Said { by: sender, step: step::ABANDON, memo, data }, true);
            Ok(())
        }
        Action::SweepStray { token, beneficiary, tag } => {
            require(*tag != 0, Error::NothingThere)?;
            let covered = c.ticket(*tag).is_some_and(|t| t.token == *token && t.seller == *beneficiary);
            require(!covered, Error::NotStray)?;
            let escrow = c.escrow();
            let from = Addr::tagged(escrow, *beneficiary, KIND_HELD, *tag);
            let held = c.held(*token, &from)?;
            require(held > 0, Error::NothingThere)?;
            let data = envelope::pack(&envelope::Envelope {
                step: step::STRAY,
                closed: false,
                disputed: false,
                by: sender,
                held: 0,
                data: Vec::new(),
            });
            c.transfer(*token, &from, &Addr::tagged(escrow, *beneficiary, KIND_PAYOUT, *tag), held, "", &data)
        }
    }
}
