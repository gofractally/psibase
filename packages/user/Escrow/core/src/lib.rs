//! The escrow of gofractally/psibase#2410 (`../DESIGN.md`): its state
//! machine, written against a trait so that the same code runs on chain
//! and in native tests over tokens's real rule (`tokens-core`'s model).
//!
//! The escrow keeps NO amount. What a ticket holds is what the token
//! ledger has at `{escrow, seller, HELD, ticket}`, read when a step needs
//! it; every payout is a transfer from there to `{escrow, party, PAYOUT,
//! ticket}`, which only the party can withdraw.

pub mod envelope;
#[cfg(test)]
mod tests;

pub use tokens_core::ledger::Addr;
pub use tokens_core::{Account, Amount, Tid};

/// The three kinds of address of a deal in the token ledger.
/// FUNDING `{buyer, escrow, 16, seed}`, in the BUYER's namespace: what
/// the buyer set aside, which the buyer takes back until the escrow, its
/// beneficiary, pulls it at `open`.
pub const KIND_FUNDING: u8 = tokens_core::kind::FIRST_FREE;
/// HELD `{escrow, seller, 16, ticket}`: only the escrow withdraws.
pub const KIND_HELD: u8 = tokens_core::kind::FIRST_FREE;
/// RELEASED `{escrow, party, 17, ticket}`: the party withdraws; so may
/// the escrow, which does so only on the buyer's request after the
/// seller's claim deadline (`Action::Reclaim`) and never otherwise.
pub const KIND_RELEASED: u8 = tokens_core::kind::FIRST_FREE + 1;
/// HELD's terms, which the escrow states in the transfer that opens it.
/// RELEASED's are what a row its trustee opens by a transfer gets.
pub const TERMS_HELD: u8 = tokens_core::terms::TRUSTEE_WITHDRAWS;
pub const TERMS_RELEASED: u8 = tokens_core::terms::DEFAULT;

/// The token ledger's limit for a memo, and what is left of its limit for
/// `data` once the escrow's envelope is around it.
pub const MAX_MEMO: usize = tokens_core::MAX_MEMO;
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
    pub const RECLAIM: u8 = 11;
    pub const FINISH: u8 = 12;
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
    /// The time (seconds) from which the seller may claim what is held.
    pub expires: u32,
    /// How long (seconds) the seller has to collect what was released
    /// to it, counted from the last payment into its RELEASED address.
    pub window: u32,
    /// When that last payment was; 0 for none yet.
    pub released_at: u32,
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
    pub fn released(&self, escrow: Account, party: Account) -> Addr {
        Addr::tagged(escrow, party, KIND_RELEASED, self.id)
    }
    pub fn funding(&self, escrow: Account) -> Addr {
        funding(self.buyer, escrow, id_parts(self.id).2)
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

/// A TICKET'S ID, made by the escrow at opening (the owner: "blocktime +
/// creator + unique u32 provided by creator of ticket, 128 bit"): the
/// block's time in seconds (32 bits), the creator's account number (64
/// bits), the creator's seed (32 bits), most significant first. As the
/// 32 hex digits of a tag: 8 of time, 16 of creator, 8 of seed. It binds
/// its creator, cannot collide across creators, and is never 0.
pub const fn ticket_id(time: u32, creator: Account, seed: u32) -> u128 {
    ((time as u128) << 96) | ((creator as u128) << 32) | seed as u128
}

/// (time, creator, seed) of an id.
pub const fn id_parts(id: u128) -> (u32, Account, u32) {
    ((id >> 96) as u32, (id >> 32) as u64, id as u32)
}

/// Where a buyer sets funds aside for a deal it is about to open: in
/// its own namespace, for the escrow, under its seed (the ticket's id
/// is not known before the block). Seed 0 is the address with no tag.
pub const fn funding(buyer: Account, escrow: Account, seed: u32) -> Addr {
    Addr::tagged(buyer, escrow, KIND_FUNDING, seed as u128)
}

/// What the token ledger answers about an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub amount: Amount,
    pub terms: u8,
    pub exists: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The token ledger refused: its own reason.
    Token(tokens_core::Error),
    NoTicket,
    TicketExists,
    IdInUse,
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
    NothingHeld,
    NothingReleased,
    NotYetReclaimable,
    NotFinished,
    WrongTerms,
    ZeroAmount,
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
            Error::IdInUse => "funds of an earlier deal are still at this id",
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
            Error::NothingHeld => "nothing is held",
            Error::NothingReleased => "nothing was released",
            Error::NotYetReclaimable => "the seller may still collect",
            Error::NotFinished => "funds of this ticket are still held or uncollected",
            Error::WrongTerms => "the held funds are not on the escrow's terms",
            Error::ZeroAmount => "amount must be more than zero",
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
    Stepped {
        ticket: Ticket,
        by: Account,
        step: u8,
        closed: bool,
        memo: String,
        data: Vec<u8>,
    },
    /// UI only, to the ticket's readers: a step moved funds; the
    /// token ledger's transfer is its record.
    Changed { ticket: u128, readers: Vec<Account> },
    /// HISTORY and UI, public.
    AgentSet {
        agent: Account,
        registered: bool,
        description: String,
    },
}

/// What the state machine needs: the escrow's own rows, the clock, and
/// the token ledger as the escrow's own account sees it.
pub trait Chain {
    /// The escrow's own account.
    fn escrow(&self) -> Account;
    fn now(&self) -> u32;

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
    /// Whether the token can still move: `false` once it is cancelled
    /// or its record is gone.
    fn token_live(&mut self, token: Tid) -> bool;
    /// Accepting the token (nothing, if it has).
    fn accept(&mut self, token: Tid) -> Result<()>;
    /// What is at an address the escrow is a party of: amount, terms,
    /// and whether there is a row at all.
    fn look(&mut self, token: Tid, addr: &Addr) -> Result<Look>;
    /// `terms`: what the transfer expects of the destination, and what
    /// a row the escrow opens by it opens with; 0 states nothing.
    fn transfer(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        data: &[u8],
        terms: u8,
    ) -> Result<()>;
    /// The amount at an address the escrow is a party of.
    fn held(&mut self, token: Tid, addr: &Addr) -> Result<Amount> {
        Ok(self.look(token, addr)?.amount)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Register {
        description: String,
    },
    Unregister,
    /// The buyer opens a deal: the escrow pulls `amount` out of
    /// `{buyer, escrow, FUNDING, ticket}`, which the buyer funded, into
    /// `{escrow, seller, HELD, ticket}`. `term`: seconds until the seller
    /// may claim what is held, and the time the seller then has to
    /// collect what was released to it; 0 for the default. `seed`: a
    /// number of the buyer's choosing, which tags its FUNDING address
    /// and is part of the ticket's id (`ticket_id`); two openings by one
    /// buyer in one second need different seeds. Answers the id.
    Open {
        seed: u32,
        agent: Account,
        seller: Account,
        token: Tid,
        amount: Amount,
        term: u32,
        memo: String,
        data: Vec<u8>,
    },
    /// The buyer releases `amount` of what is held to the seller; 0 for all.
    Release {
        ticket: u128,
        amount: Amount,
        memo: String,
        data: Vec<u8>,
    },
    /// The seller pays the buyer back `amount` of what is held; 0 for all.
    Refund {
        ticket: u128,
        amount: Amount,
        memo: String,
        data: Vec<u8>,
    },
    Dispute {
        ticket: u128,
        memo: String,
        data: Vec<u8>,
    },
    /// The agent divides what is held of a disputed ticket.
    Resolve {
        ticket: u128,
        to_seller: Amount,
        to_buyer: Amount,
        memo: String,
        data: Vec<u8>,
    },
    Propose {
        ticket: u128,
        to_seller: Amount,
        to_buyer: Amount,
        memo: String,
        data: Vec<u8>,
    },
    Withdraw {
        ticket: u128,
        memo: String,
        data: Vec<u8>,
    },
    Accept {
        ticket: u128,
        to_seller: Amount,
        to_buyer: Amount,
        memo: String,
        data: Vec<u8>,
    },
    /// The seller has what is held released to it, after the expiry.
    Claim {
        ticket: u128,
        memo: String,
        data: Vec<u8>,
    },
    /// The buyer takes back what was released to the seller and the
    /// seller did not collect within its time. THE ONLY WAY THE ESCROW
    /// EVER WITHDRAWS FROM A RELEASED ADDRESS.
    Reclaim {
        ticket: u128,
        memo: String,
        data: Vec<u8>,
    },
    /// Removes a ticket of which nothing is held and nothing released
    /// to the seller is uncollected. Anyone.
    Finish {
        ticket: u128,
    },
    /// Closes a ticket whose token is cancelled or gone.
    Abandon {
        ticket: u128,
        memo: String,
        data: Vec<u8>,
    },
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

fn envelope_of(t: &Ticket, said: &Said, left: Amount, closes: bool) -> Vec<u8> {
    envelope::pack(&envelope::Envelope {
        step: said.step,
        closed: closes,
        disputed: t.disputed,
        by: said.by,
        held: left,
        buyer: t.buyer,
        agent: t.agent,
        expires: t.expires,
        data: said.data.to_vec(),
    })
}

/// The ticket is done when nothing is held and nothing released to the
/// seller waits to be collected. `held`: what the HELD address has now.
fn done<C: Chain>(c: &mut C, t: &Ticket, held: Amount) -> Result<bool> {
    let escrow = c.escrow();
    Ok(held == 0 && c.held(t.token, &t.released(escrow, t.seller))? == 0)
}

/// ONE MOVEMENT out of the ticket's HELD address to a party's RELEASED
/// address, with the step's envelope as the transfer's data. `closes`:
/// the ticket is removed by this step.
fn pay<C: Chain>(
    c: &mut C,
    t: &Ticket,
    to: Account,
    amount: Amount,
    left: Amount,
    closes: bool,
    said: &Said,
) -> Result<()> {
    let escrow = c.escrow();
    c.transfer(
        t.token,
        &t.held(escrow),
        &t.released(escrow, to),
        amount,
        said.memo,
        &envelope_of(t, said, left, closes),
        0,
    )
}

/// After a step that paid: the ticket is removed when it is done, and
/// otherwise written if the seller was paid (its time to collect starts
/// again). The live notice goes out either way.
fn after<C: Chain>(c: &mut C, mut t: Ticket, closes: bool, seller_paid: bool) {
    if closes {
        c.remove_ticket(&t);
    } else if seller_paid || c.ticket(t.id).as_ref() != Some(&t) {
        if seller_paid {
            t.released_at = c.now();
        }
        c.put_ticket(&t, false);
    }
    c.emit(Event::Changed {
        ticket: t.id,
        readers: t.readers(),
    });
}

/// Pays `amount` of what is held to one party (0: all of it).
fn pay_one<C: Chain>(
    c: &mut C,
    t: &Ticket,
    to: Account,
    amount: Amount,
    said: &Said,
) -> Result<()> {
    let escrow = c.escrow();
    let held = c.held(t.token, &t.held(escrow))?;
    require(held > 0, Error::NothingHeld)?;
    let amount = if amount == 0 { held } else { amount };
    require(amount <= held, Error::MoreThanHeld)?;
    // A payment to the buyer that empties HELD closes the ticket if the
    // seller has nothing to collect; one to the seller never does.
    let closes = to == t.buyer && done(c, t, held - amount)?;
    pay(c, t, to, amount, held - amount, closes, said)?;
    after(c, t.clone(), closes, to == t.seller);
    Ok(())
}

/// Divides ALL that is held between the seller and the buyer.
fn split<C: Chain>(
    c: &mut C,
    t: &Ticket,
    to_seller: Amount,
    to_buyer: Amount,
    said: &Said,
) -> Result<()> {
    let escrow = c.escrow();
    let held = c.held(t.token, &t.held(escrow))?;
    require(held > 0, Error::NothingHeld)?;
    require(
        to_seller.checked_add(to_buyer) == Some(held),
        Error::PartsDiffer,
    )?;
    let closes = to_seller == 0 && done(c, t, 0)?;
    if to_seller > 0 {
        pay(c, t, t.seller, to_seller, to_buyer, false, said)?;
    }
    if to_buyer > 0 {
        // What is left is read again: a token whose issuer delivers
        // otherwise than was asked must not make this payment fail.
        let left = if to_seller > 0 {
            c.held(t.token, &t.held(escrow))?
        } else {
            to_buyer
        };
        if left > 0 {
            pay(c, t, t.buyer, left, 0, closes, said)?;
        }
    }
    after(c, t.clone(), closes, to_seller > 0);
    Ok(())
}

/// Runs one action as `sender`; answers the id of a ticket it opened.
/// On `Err` everything the chain was told is discarded: on chain the
/// transaction aborts.
pub fn execute<C: Chain>(c: &mut C, sender: Account, action: &Action) -> Result<Option<u128>> {
    let opened = match action {
        Action::Open { seed, .. } => Some(ticket_id(c.now(), sender, *seed)),
        _ => None,
    };
    run(c, sender, action).map(|()| opened)
}

fn run<C: Chain>(c: &mut C, sender: Account, action: &Action) -> Result<()> {
    let get = |c: &C, id: u128| c.ticket(id).ok_or(Error::NoTicket);
    match action {
        Action::Register { description } => {
            require(
                description.len() <= MAX_DESCRIPTION,
                Error::DescriptionTooLong,
            )?;
            require(!c.is_agent(sender), Error::AlreadyAgent)?;
            c.set_agent(sender, Some(description));
            c.emit(Event::AgentSet {
                agent: sender,
                registered: true,
                description: description.clone(),
            });
            Ok(())
        }
        Action::Unregister => {
            require(c.is_agent(sender), Error::NotAgent)?;
            c.set_agent(sender, None);
            c.emit(Event::AgentSet {
                agent: sender,
                registered: false,
                description: String::new(),
            });
            Ok(())
        }
        Action::Open {
            seed,
            agent,
            seller,
            token,
            amount,
            term,
            memo,
            data,
        } => {
            bounded(memo, data)?;
            require(*amount > 0, Error::ZeroAmount)?;
            require(
                sender != *seller && sender != *agent && seller != agent,
                Error::SameParty,
            )?;
            require(*term <= MAX_EXPIRY, Error::BadExpiry)?;
            require(c.is_agent(*agent), Error::NotAgent)?;
            let id = ticket_id(c.now(), sender, *seed);
            require(c.ticket(id).is_none(), Error::TicketExists)?;
            let window = if *term == 0 { DEFAULT_EXPIRY } else { *term };
            let t = Ticket {
                id,
                token: *token,
                buyer: sender,
                seller: *seller,
                agent: *agent,
                expires: c.now().saturating_add(window),
                window,
                released_at: 0,
                disputed: false,
                proposer: 0,
                to_seller: 0,
                to_buyer: 0,
            };
            let escrow = c.escrow();
            let held = t.held(escrow);
            // AN ID IS NOT REUSED WHILE FUNDS OF AN EARLIER DEAL ARE AT
            // ITS ADDRESSES. A finished ticket's row is gone, but what
            // was released or refunded under it waits in RELEASED rows
            // until collected; a new ticket under the same id naming
            // that party as its SELLER would make those funds
            // reclaimable by the new buyer.
            require(
                c.held(*token, &held)? == 0 && c.held(*token, &t.released(escrow, *seller))? == 0,
                Error::IdInUse,
            )?;
            // The escrow holds the token as a trustee: it must have
            // accepted it. Then ONE transfer, the escrow's own
            // withdrawal from the buyer's FUNDING row, opens HELD on
            // the terms it states: only the trustee withdraws.
            c.accept(*token)?;
            let said = Said {
                by: sender,
                step: step::OPEN,
                memo,
                data,
            };
            c.transfer(
                *token,
                &t.funding(escrow),
                &held,
                *amount,
                memo,
                &envelope_of(&t, &said, *amount, false),
                TERMS_HELD,
            )?;
            // VERIFIED, not assumed: what the ledger now answers for
            // HELD is a row on exactly those terms. (A token whose
            // issuer handles transfers itself may have done otherwise.)
            let now = c.look(*token, &held)?;
            require(
                now.exists && now.terms == TERMS_HELD && now.amount > 0,
                Error::WrongTerms,
            )?;
            c.put_ticket(&t, true);
            c.emit(Event::Changed {
                ticket: t.id,
                readers: t.readers(),
            });
            Ok(())
        }
        Action::Release {
            ticket,
            amount,
            memo,
            data,
        } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.buyer, Error::NotBuyer)?;
            pay_one(
                c,
                &t,
                t.seller,
                *amount,
                &Said {
                    by: sender,
                    step: step::RELEASE,
                    memo,
                    data,
                },
            )
        }
        Action::Refund {
            ticket,
            amount,
            memo,
            data,
        } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.seller, Error::NotSeller)?;
            pay_one(
                c,
                &t,
                t.buyer,
                *amount,
                &Said {
                    by: sender,
                    step: step::REFUND,
                    memo,
                    data,
                },
            )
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
            stepped(
                c,
                &t,
                &Said {
                    by: sender,
                    step: step::DISPUTE,
                    memo,
                    data,
                },
                false,
            );
            Ok(())
        }
        Action::Resolve {
            ticket,
            to_seller,
            to_buyer,
            memo,
            data,
        } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.agent, Error::NotTheAgent)?;
            require(t.disputed, Error::NotDisputed)?;
            split(
                c,
                &t,
                *to_seller,
                *to_buyer,
                &Said {
                    by: sender,
                    step: step::RESOLVE,
                    memo,
                    data,
                },
            )
        }
        Action::Propose {
            ticket,
            to_seller,
            to_buyer,
            memo,
            data,
        } => {
            bounded(memo, data)?;
            let mut t = get(c, *ticket)?;
            require(sender == t.buyer || sender == t.seller, Error::NotParty)?;
            t.proposer = sender;
            t.to_seller = *to_seller;
            t.to_buyer = *to_buyer;
            c.put_ticket(&t, false);
            stepped(
                c,
                &t,
                &Said {
                    by: sender,
                    step: step::PROPOSE,
                    memo,
                    data,
                },
                false,
            );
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
            stepped(
                c,
                &t,
                &Said {
                    by: sender,
                    step: step::WITHDRAW,
                    memo,
                    data,
                },
                false,
            );
            Ok(())
        }
        Action::Accept {
            ticket,
            to_seller,
            to_buyer,
            memo,
            data,
        } => {
            bounded(memo, data)?;
            let mut t = get(c, *ticket)?;
            require(sender == t.buyer || sender == t.seller, Error::NotParty)?;
            require(t.proposer != 0, Error::NoProposal)?;
            require(sender != t.proposer, Error::OwnProposal)?;
            require(
                t.to_seller == *to_seller && t.to_buyer == *to_buyer,
                Error::ProposalDiffers,
            )?;
            // The proposal is used up, whether or not the ticket stays
            // (it stays while the seller has something to collect).
            t.proposer = 0;
            t.to_seller = 0;
            t.to_buyer = 0;
            split(
                c,
                &t,
                *to_seller,
                *to_buyer,
                &Said {
                    by: sender,
                    step: step::ACCEPT,
                    memo,
                    data,
                },
            )
        }
        Action::Claim { ticket, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.seller, Error::NotSeller)?;
            require(!t.disputed, Error::Disputed)?;
            require(c.now() >= t.expires, Error::NotExpired)?;
            pay_one(
                c,
                &t,
                t.seller,
                0,
                &Said {
                    by: sender,
                    step: step::CLAIM,
                    memo,
                    data,
                },
            )
        }
        Action::Reclaim { ticket, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(sender == t.buyer, Error::NotBuyer)?;
            require(t.released_at != 0, Error::NothingReleased)?;
            require(
                c.now() >= t.released_at.saturating_add(t.window),
                Error::NotYetReclaimable,
            )?;
            let escrow = c.escrow();
            let waiting = c.held(t.token, &t.released(escrow, t.seller))?;
            require(waiting > 0, Error::NothingReleased)?;
            let held = c.held(t.token, &t.held(escrow))?;
            let said = Said {
                by: sender,
                step: step::RECLAIM,
                memo,
                data,
            };
            let closes = held == 0;
            c.transfer(
                t.token,
                &t.released(escrow, t.seller),
                &t.released(escrow, t.buyer),
                waiting,
                memo,
                &envelope_of(&t, &said, held, closes),
                0,
            )?;
            after(c, t, closes, false);
            Ok(())
        }
        Action::Finish { ticket } => {
            let t = get(c, *ticket)?;
            let escrow = c.escrow();
            let held = c.held(t.token, &t.held(escrow))?;
            require(done(c, &t, held)?, Error::NotFinished)?;
            c.remove_ticket(&t);
            stepped(
                c,
                &t,
                &Said {
                    by: sender,
                    step: step::FINISH,
                    memo: "",
                    data: &[],
                },
                true,
            );
            Ok(())
        }
        Action::Abandon { ticket, memo, data } => {
            bounded(memo, data)?;
            let t = get(c, *ticket)?;
            require(t.parties().contains(&sender), Error::NotParty)?;
            require(!c.token_live(t.token), Error::TokenLive)?;
            c.remove_ticket(&t);
            stepped(
                c,
                &t,
                &Said {
                    by: sender,
                    step: step::ABANDON,
                    memo,
                    data,
                },
                true,
            );
            Ok(())
        }
    }
}
