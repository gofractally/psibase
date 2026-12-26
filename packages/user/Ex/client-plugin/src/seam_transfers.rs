//! THE PERSON'S TRANSFERS WITH THE EXCHANGE: the wallet plugin's live
//! `transfersWith(token, first, after)` (the entries of the signed-in
//! person's own history in which the app that asks is the trustee or the
//! beneficiary of either address, each as the token service's log holds
//! it, newest first). The wallet keeps every transfer of a person for 548
//! days; the exchange keeps no list of them and asks its own query service
//! for none. No grant is needed: the token service answers each of these
//! transfers to the exchange's own account already.
//!
//! A PAGE is what the wallet kept of `first` entries of the person's
//! history after the entry `after` (none: from the newest). It can hold
//! fewer than were read, or NONE, with `more` true: the person's other
//! transfers are read past by the wallet. `end` is the number of the last
//! entry READ, which is where the next page goes on from, and it is past
//! the last transfer of a page that left some out. A page's length says
//! nothing.
//!
//! EVERY PAGE IS ASKED FOR ONCE (`lib.rs`, `transfers_page`): the query is
//! opened, the first page the wallet says is taken, and the query is let
//! go of. (The wallet would answer the newest page again on a movement
//! that names the person. That is not used: what says that newer
//! transfers may exist is what begins a walk of the history already, and
//! a walk reads the newest page anew.)
//!
//! AN ACCOUNT IS TEXT HERE, AND EQUAL TEXT IS NOT PROMISED: a hashed
//! account comes as its spelling where the host has one, or as the `#`
//! text of its number. [`same`] is the ONE place that says whether a text
//! names an account: by NUMBER.
//!
//! The query is prepared when this crate is built, against the schema the
//! wallet's plugin publishes (`tokens-client-api`'s `schema.bin`): a
//! wallet whose `transfersWith` is defined otherwise answers "other
//! definitions", and this plugin then says so, not a wrong line.

psio_pql_macros::pql_query! {
    pub mod transfers_with,
    schema = "../../Tokens/client-plugin/api/schema.bin",
    query = "query($first: Int!, $after: UInt64) { transfersWith(token: 0, first: $first, after: $after) { edges { node { seq time tokenId from { trustee beneficiary kind tag } to { trustee beneficiary kind tag } units memo data } } pageInfo { hasNextPage endCursor } } }",
}

/// How many entries of the person's history one page reads (the wallet's
/// most).
pub const FIRST: u32 = 100;

/// The words for a wallet whose `transfersWith` is not the one this was built against.
pub const OTHER_WALLET: &str =
    "the wallet's plugin is another version: the transfers cannot be read";

/// WHETHER `text` NAMES THE ACCOUNT `number`: by the number of the text (a
/// spelling, or the `#` text of a number), never by its letters. A text
/// that is no account's names nobody.
pub fn same(text: &str, number: u64) -> bool {
    number != 0 && crate::names::number(text) == number
}

/// The time of an entry of the person's history, from its number: the
/// block's, in seconds (the number's high half: `tokens_client_api`,
/// `AppTransfer::time`). For the end of a page that answered no transfer
/// there.
pub fn time_of(seq: u64) -> u32 {
    (seq >> 32) as u32
}

/// An address of a transfer, as the wallet says it: its accounts as text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub trustee: String,
    pub beneficiary: String,
    pub kind: u8,
    pub tag: u64,
}

/// One transfer between the person and the exchange, as the log holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Transfer {
    /// The transfer's number: its place in the person's history.
    pub seq: u64,
    pub time: u32,
    pub token: u32,
    pub from: Row,
    pub to: Row,
    /// What moved, in the token's smallest unit.
    pub units: u64,
    pub memo: String,
    /// The bytes the transfer carried (pjson); empty: none.
    pub data: Vec<u8>,
}

/// One page, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub rows: Vec<Transfer>,
    /// The number of the last entry the wallet READ: the next `after`.
    /// 0: it read none (the person's history has no entry there).
    pub end: u64,
    /// Older entries were not read.
    pub more: bool,
}

/// The request for the page after the entry `after` (none: the newest).
pub fn request(after: Option<u64>) -> Result<Vec<u8>, String> {
    transfers_with::Variables {
        first: FIRST,
        after,
    }
    .request()
    .map_err(str::to_string)
}

/// One answer of the query. `Ok(None)`: the wallet has not read yet (it
/// answers again when it has). `Err`: the field failed, in the wallet's
/// words; or the page says that older entries exist and not where to go
/// on from, which no walk can follow.
pub fn read(answer: &[u8]) -> Result<Option<Page>, String> {
    let data = match transfers_with::read(answer)
        .map_err(|_| "the wallet's answer could not be read".to_string())?
    {
        transfers_with::Answer::Data { errors, .. } if !errors.is_empty() => {
            return Err(errors[0].message.clone())
        }
        transfers_with::Answer::Data { data, .. } => data,
        transfers_with::Answer::Refused(why) => return Err(why),
        transfers_with::Answer::OtherDefinitions => return Err(OTHER_WALLET.to_string()),
    };
    // (Null twice over: a field that may fail, of a value that may not be there yet.)
    let Some(said) = data.and_then(|d| d.transfers_with).flatten() else {
        return Ok(None);
    };
    let rows = said
        .edges
        .iter()
        .map(|edge| {
            let t = &edge.node;
            Transfer {
                seq: t.seq,
                time: t.time,
                token: t.token_id,
                from: Row {
                    trustee: t.from.trustee.clone(),
                    beneficiary: t.from.beneficiary.clone(),
                    kind: t.from.kind,
                    tag: t.from.tag,
                },
                to: Row {
                    trustee: t.to.trustee.clone(),
                    beneficiary: t.to.beneficiary.clone(),
                    kind: t.to.kind,
                    tag: t.to.tag,
                },
                units: t.units,
                memo: t.memo.clone(),
                data: t.data.clone(),
            }
        })
        .collect();
    let more = said.page_info.has_next_page;
    let end = said.page_info.end_cursor.unwrap_or(0);
    if more && end == 0 {
        return Err("the wallet says older transfers exist and not where they go on from".into());
    }
    Ok(Some(Page { rows, end, more }))
}
