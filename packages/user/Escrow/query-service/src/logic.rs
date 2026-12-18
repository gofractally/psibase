//! What the escrow's queries decide, with no chain under it: who reads a
//! ticket, what a stored transfer of the token service is (a step of a
//! ticket or a plain movement), and the merged history of a ticket.
//!
//! THE ORDER OF THE TWO SOURCES. A stored event's row number (`ROWID`) is
//! its number in the chain's one sequence of history events, whichever
//! service emitted it: the token service's transfers and the escrow's own
//! `stepped` events are merged by it.
//!
//! A TICKET'S NUMBER IS NEVER GIVEN TWICE (the escrow counts them), so the
//! events of one tag are one deal's. They are cut into DEALS all the same,
//! one for each opening, and who reads an event is decided by the parties
//! of the deal it belongs to, never by the parties of whatever ticket has
//! the number now: a reader's access does not rest on the count.
//!
//! A NUMBER IN TEXT is its decimal digits (`number_text`, `number_value`):
//! in a query, in a link, on a page. In the stored events it is the
//! number's 64 bits as a SIGNED number (`stored`), as the token service
//! stores a tag: the stored history is read through SQLite, which has no
//! unsigned 64-bit number.

use escrow_core::envelope::{self, Envelope};
use escrow_core::{step, Account, Addr, KIND_HELD, KIND_RELEASED};

/// What an asker is told of a ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Nothing, and not whether there is such a ticket.
    None,
    /// The named agent before a dispute: id, parties, token, expiry.
    Brief,
    /// A party, or the agent of a disputed ticket: everything.
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parties {
    pub buyer: Account,
    pub seller: Account,
    pub agent: Account,
}

/// THE ACCESS RULE (the owner's; `DESIGN.md` section 7): the buyer and
/// the seller read everything of their ticket; the agent reads everything
/// once the ticket is disputed and before that only that it is the agent;
/// nobody else reads anything.
pub fn access(asker: Option<Account>, parties: &Parties, disputed: bool) -> Access {
    match asker {
        Some(0) | None => Access::None,
        Some(a) if a == parties.buyer || a == parties.seller => Access::Full,
        Some(a) if a == parties.agent => {
            if disputed {
                Access::Full
            } else {
                Access::Brief
            }
        }
        Some(_) => Access::None,
    }
}

/// The asker's part in a ticket, as the site names it.
pub fn roles(asker: Account, parties: &Parties) -> Vec<&'static str> {
    let mut roles = Vec::new();
    if asker == parties.buyer {
        roles.push("buyer");
    }
    if asker == parties.seller {
        roles.push("seller");
    }
    if asker == parties.agent {
        roles.push("agent");
    }
    roles
}

/// One transfer of the token service's history log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    pub rowid: u64,
    pub token: u32,
    pub from: Addr,
    pub to: Addr,
    pub amount: u64,
    pub memo: String,
    /// The transfer's data as it was sent (pjson).
    pub data: Vec<u8>,
    /// The sender the token service recorded.
    pub by: Account,
}

/// One stored `stepped` event of the escrow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stepped {
    /// The event's row in the stored history: what the read of it is
    /// paged by, and nothing else.
    pub rowid: u64,
    /// THE STEP'S PLACE IN HISTORY: the number of the chain's sequence the
    /// escrow took when it emitted the event. The token service's
    /// transfers are numbered from the same sequence.
    pub seq: u64,
    pub token: u32,
    pub parties: Parties,
    pub by: Account,
    pub step: u8,
    pub expires: u32,
    pub disputed: bool,
    pub proposer: Account,
    pub prop_seller: u64,
    pub prop_buyer: u64,
    pub closed: bool,
    pub memo: String,
    pub data: Vec<u8>,
}

type Json = serde_json::Value;

fn number(row: &Json, name: &str) -> Result<u64, String> {
    let v = &row[name];
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .or_else(|| v.as_bool().map(u64::from))
        .ok_or_else(|| format!("{name}: not a number"))
}

/// A 64-bit number a stored event's column holds as a signed number (a
/// bare number, or its digits): its bits.
fn signed(row: &Json, name: &str) -> Result<u64, String> {
    let v = &row[name];
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
        .map(|stored| stored as u64)
        .ok_or_else(|| format!("{name}: not a number"))
}

fn rowid(row: &Json) -> Result<u64, String> {
    number(row, "ROWID").or_else(|_| number(row, "rowid"))
}

fn text<'a>(row: &'a Json, name: &str) -> Result<&'a str, String> {
    row[name]
        .as_str()
        .ok_or_else(|| format!("{name}: not text"))
}

fn account(row: &Json, name: &str) -> Result<Account, String> {
    let name_text = text(row, name)?;
    if name_text.is_empty() {
        return Ok(0);
    }
    psibase::AccountNumber::from_exact(name_text)
        .map(|a| a.value)
        .map_err(|_| format!("{name}: not an account"))
}

fn flag(row: &Json, name: &str) -> Result<bool, String> {
    let v = &row[name];
    v.as_bool()
        .or_else(|| v.as_u64().map(|n| n != 0))
        .or_else(|| match v.as_str() {
            Some("true") | Some("1") => Some(true),
            Some("false") | Some("0") => Some(false),
            _ => None,
        })
        .ok_or_else(|| format!("{name}: not a flag"))
}

/// Bytes as the events reader writes them: hex digits.
pub fn unhex(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
        .collect()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Bytes as the events reader writes them: hex digits for a field the
/// event declares as bytes, a list of numbers for a list of `u8`.
fn bytes(row: &Json, name: &str) -> Result<Vec<u8>, String> {
    let not = || format!("{name}: not bytes: {}", row[name]);
    match &row[name] {
        Json::String(hex) => unhex(hex).ok_or_else(not),
        Json::Array(list) => list
            .iter()
            .map(|b| {
                b.as_u64()
                    .and_then(|b| u8::try_from(b).ok())
                    .ok_or_else(not)
            })
            .collect(),
        // (What the events reader cannot show, it gives as nothing.)
        Json::Null => Ok(Vec::new()),
        _ => Err(not()),
    }
}

/// A ticket's number as text: its decimal digits.
pub fn number_text(id: u64) -> String {
    id.to_string()
}

/// The number a text names: decimal digits and nothing else, no leading
/// zero, not 0 (no ticket has the number 0), at most 64 bits.
pub fn number_value(text: &str) -> Option<u64> {
    if text.is_empty() || text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A number (a ticket's, a tag) as a stored event's column has it: its
/// 64 bits as a signed number.
pub const fn stored(number: u64) -> i64 {
    number as i64
}

impl Transfer {
    /// A transfer as the token service's `transfersIn` answers it. Its
    /// place in history (`rowid`) is its number.
    pub fn of(t: &r_tokens::TransferRecord) -> Transfer {
        let addr = |a: &psibase::services::tokens::Address| Addr {
            trustee: a.trustee.value,
            beneficiary: a.beneficiary.value,
            kind: a.kind.0,
            tag: a.tag.0,
        };
        Transfer {
            rowid: t.seq.0,
            token: t.token_id,
            from: addr(&t.from),
            to: addr(&t.to),
            amount: t.amount,
            memo: t.memo.clone(),
            data: t.data.clone(),
            by: t.by.value,
        }
    }
}

/// The rows of the escrow's stored `stepped` events: a JSON array.
pub fn stepped_from_json(json: &str) -> Result<Vec<Stepped>, String> {
    let rows: Vec<Json> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    rows.iter()
        .map(|row| {
            Ok(Stepped {
                rowid: rowid(row)?,
                seq: signed(row, "seq")?,
                token: number(row, "token_id")? as u32,
                parties: Parties {
                    buyer: account(row, "buyer")?,
                    seller: account(row, "seller")?,
                    agent: account(row, "agent")?,
                },
                by: account(row, "by")?,
                step: number(row, "step")? as u8,
                expires: number(row, "expires")? as u32,
                disputed: flag(row, "disputed")?,
                proposer: account(row, "proposer")?,
                prop_seller: number(row, "prop_seller")?,
                prop_buyer: number(row, "prop_buyer")?,
                closed: flag(row, "closed")?,
                memo: text(row, "memo")?.to_string(),
                data: bytes(row, "data")?,
            })
        })
        .collect()
}

/// What one line of a ticket's history is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// A STEP THAT MOVED FUNDS: a transfer the escrow itself sent, with
    /// its envelope (`envelope::step_of`, and nothing less).
    Paid(Envelope),
    /// A step that moved nothing: the escrow's own event.
    Said(Stepped),
    /// A transfer in or out of one of the ticket's rows that is NOT a
    /// step: a party collecting, the seller adding to its row, an issuer
    /// taking. Shown with its memo and never as a step, whatever its
    /// data says.
    Moved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The entry's place in history: its number of the chain's sequence
    /// (a transfer's `Seq`, a step's `seq`).
    pub rowid: u64,
    pub what: What,
    /// The transfer, for `Paid` and `Moved`.
    pub transfer: Option<Transfer>,
}

impl Entry {
    pub fn step(&self) -> Option<u8> {
        match &self.what {
            What::Paid(e) => Some(e.step),
            What::Said(s) => Some(s.step),
            What::Moved => None,
        }
    }
    pub fn disputed(&self) -> bool {
        match &self.what {
            What::Paid(e) => e.disputed,
            What::Said(s) => s.disputed,
            What::Moved => false,
        }
    }
    pub fn closed(&self) -> bool {
        match &self.what {
            What::Paid(e) => e.closed,
            What::Said(s) => s.closed,
            What::Moved => false,
        }
    }
}

/// Whether an address is one of the escrow's rows of a ticket.
fn own(escrow: Account, a: &Addr) -> bool {
    a.trustee == escrow && (a.kind == KIND_HELD || a.kind == KIND_RELEASED) && a.tag != 0
}

/// One transfer as a line of history: a step only if `step_of` says so.
pub fn entry_of(escrow: Account, t: Transfer) -> Entry {
    let what = match envelope::step_of(escrow, t.by, &t.from, &t.to, &t.data) {
        Some(e) => What::Paid(e),
        None => What::Moved,
    };
    Entry {
        rowid: t.rowid,
        what,
        transfer: Some(t),
    }
}

/// THE MERGE: both lists in the order things happened, which is the
/// order of their numbers: the token service numbers its transfers from
/// the chain's sequence and the escrow its own events from the same.
pub fn merge(escrow: Account, transfers: Vec<Transfer>, stepped: Vec<Stepped>) -> Vec<Entry> {
    let mut entries: Vec<Entry> = transfers.into_iter().map(|t| entry_of(escrow, t)).collect();
    entries.extend(stepped.into_iter().map(|s| Entry {
        rowid: s.seq,
        what: What::Said(s),
        transfer: None,
    }));
    entries.sort_by_key(|e| e.rowid);
    entries
}

/// One opening of a ticket and what followed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deal {
    pub token: u32,
    pub parties: Parties,
    pub expires: u32,
    /// A dispute was filed on it.
    pub disputed: bool,
    /// A step closed it.
    pub closed: bool,
    pub entries: Vec<Entry>,
}

/// The party whose row of the escrow a plain movement touched.
fn mover(escrow: Account, t: &Transfer) -> Option<Account> {
    if own(escrow, &t.from) {
        Some(t.from.beneficiary)
    } else if own(escrow, &t.to) {
        Some(t.to.beneficiary)
    } else {
        None
    }
}

/// The parties a funded step names: the buyer and the agent are in the
/// envelope, the seller is the beneficiary of the HELD row (for a
/// reclaim, which has no HELD row, of the released row the funds left).
fn parties_of(escrow: Account, e: &Envelope, t: &Transfer) -> Option<Parties> {
    let held = |a: &Addr| a.trustee == escrow && a.kind == KIND_HELD;
    let seller = if held(&t.to) {
        t.to.beneficiary
    } else if held(&t.from) {
        t.from.beneficiary
    } else if e.step == step::RECLAIM && own(escrow, &t.from) {
        t.from.beneficiary
    } else {
        return None;
    };
    Some(Parties {
        buyer: e.buyer,
        seller,
        agent: e.agent,
    })
}

/// THE DEALS of one tag's merged history. A deal starts at an opening
/// (the escrow's pull into HELD), or, where the token service stored no
/// transfer for it (a token whose issuer answers the transfer itself), at
/// the first event of the escrow's that names other parties than the deal
/// before. A plain movement belongs to the latest deal in which the party
/// whose row it touched is the buyer or the seller; it is dropped if
/// there is none.
pub fn deals(escrow: Account, entries: Vec<Entry>) -> Vec<Deal> {
    let mut deals: Vec<Deal> = Vec::new();
    for entry in entries {
        let named = match (&entry.what, &entry.transfer) {
            (What::Paid(e), Some(t)) => match parties_of(escrow, e, t) {
                Some(parties) => Some((parties, t.token, e.expires)),
                None => continue,
            },
            (What::Said(s), _) => Some((s.parties, s.token, s.expires)),
            _ => None,
        };
        match named {
            Some((parties, token, expires)) => {
                let opening = entry.step() == Some(step::OPEN);
                if opening || deals.last().is_none_or(|d| d.parties != parties) {
                    deals.push(Deal {
                        token,
                        parties,
                        expires,
                        disputed: false,
                        closed: false,
                        entries: Vec::new(),
                    });
                }
                let deal = deals.last_mut().unwrap();
                deal.disputed |= entry.disputed() || entry.step() == Some(step::DISPUTE);
                deal.closed |= entry.closed();
                deal.entries.push(entry);
            }
            None => {
                let Some(party) = entry.transfer.as_ref().and_then(|t| mover(escrow, t)) else {
                    continue;
                };
                if let Some(deal) = deals
                    .iter_mut()
                    .rev()
                    .find(|d| d.parties.buyer == party || d.parties.seller == party)
                {
                    deal.entries.push(entry);
                }
            }
        }
    }
    deals
}

/// The deal an asker is answered about, and how much of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picked<'a> {
    /// `None`: the ticket's row is there and no stored event of it is.
    pub deal: Option<&'a Deal>,
    pub access: Access,
    /// It is the ticket the escrow has now.
    pub open: bool,
}

/// WHICH DEAL OF A NUMBER AN ASKER READS: the ticket the escrow has now
/// (`open`: its parties and whether it is disputed, from its row), if the
/// asker reads it; otherwise the latest earlier deal the asker reads.
/// `None`: nothing, which is also the answer where there is no such number.
pub fn pick<'a>(
    asker: Option<Account>,
    open: Option<(Parties, bool)>,
    deals: &'a [Deal],
) -> Option<Picked<'a>> {
    let mut past = deals;
    if let Some((parties, disputed)) = open {
        let current = deals.last().filter(|d| d.parties == parties && !d.closed);
        if current.is_some() {
            past = &deals[..deals.len() - 1];
        }
        let access = access(asker, &parties, disputed);
        if access != Access::None {
            return Some(Picked {
                deal: current,
                access,
                open: true,
            });
        }
    }
    past.iter().rev().find_map(|deal| {
        let access = access(asker, &deal.parties, deal.disputed);
        (access != Access::None).then_some(Picked {
            deal: Some(deal),
            access,
            open: false,
        })
    })
}

/// The history an asker is given: the lines of the deal it reads in
/// full; `None` (a refusal that says nothing) otherwise.
pub fn history<'a>(
    asker: Option<Account>,
    open: Option<(Parties, bool)>,
    deals: &'a [Deal],
) -> Option<&'a [Entry]> {
    let picked = pick(asker, open, deals)?;
    if picked.access != Access::Full {
        return None;
    }
    Some(picked.deal.map_or(&[][..], |d| &d.entries))
}

/// A row of what a trustee holds, as far as the list of what waits for
/// one account needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub token: u32,
    pub beneficiary: Account,
    pub kind: u8,
    pub tag: u64,
    pub amount: u64,
}

/// One read of the trustee's rows, which are in the order token,
/// beneficiary, kind, tag: the rows after `after`.
pub type Seek = (u32, Account, u8, u64);

/// WHAT WAITS FOR ONE ACCOUNT, ACROSS TOKENS, from a list ordered by
/// token first: where to read next after a page that started after
/// `asked`, and which of its rows are the account's released rows.
/// `None`: the list is exhausted for this account.
///
/// The released rows of `account` in one token are together, right after
/// `(token, account, RELEASED, 0)`. A page that ends inside them is
/// continued after its last row; one that has left them is continued at
/// the same place in the next token that has any row.
pub fn next_seek(
    account: Account,
    asked: Seek,
    page: &[Row],
    more: bool,
) -> (Vec<Row>, Option<Seek>) {
    let token = asked.0;
    let mine: Vec<Row> = page
        .iter()
        .take_while(|r| r.token == token && r.beneficiary == account && r.kind == KIND_RELEASED)
        .cloned()
        .collect();
    let next = if mine.len() == page.len() {
        // All of the page is the account's: more of the same token, if
        // there is more at all.
        match page.last() {
            Some(last) if more => Some((last.token, last.beneficiary, last.kind, last.tag)),
            _ => None,
        }
    } else {
        // The first row that is not the account's. In the token asked
        // about it is past the account's rows there: the next token. In a
        // later token it is that token's FIRST row: at or before the
        // account's place there, that token is read from the account's
        // place; past it, the account has nothing there either.
        let other = &page[mine.len()];
        let next_token =
            if other.token > token && (other.beneficiary, other.kind) <= (account, KIND_RELEASED) {
                Some(other.token)
            } else {
                other.token.checked_add(1)
            };
        next_token.map(|t| (t, account, KIND_RELEASED, 0))
    };
    (mine, next)
}
