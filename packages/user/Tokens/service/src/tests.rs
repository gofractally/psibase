//! The service on a simulated chain, held to the same rules as the model:
//! one sequence of random actions is played to both, and after every
//! action the outcomes must agree, and every so often the stored rows
//! and the events.

#![allow(non_snake_case)]

use crate::tables::tables::*;
use crate::{Address, Wrapper};
use crate::{Kind, KindName, Orders, Proxies, Seq, Tag, Terms, TokenSettings, TransferFlags};
use psibase::services::token_types::{Precision, Quantity};
use psibase::*;
use std::collections::{BTreeMap, BTreeSet};
use tokens_core::actions::{Action, Done};
use tokens_core::events::{self, Audience, Event};
use tokens_core::ledger::{Addr, Ledger};
use tokens_core::model::fuzz::{
    handler, likely_action, random_action, Cast, Rng, EXCHANGE_TERMS, FUEL, FUEL_TERMS, TRADING,
};
use tokens_core::model::MemLedger;
use tokens_core::{flag, kind, orders, terms, Account, State, Tid};

fn n(a: Account) -> AccountNumber {
    AccountNumber::new(a)
}

/// A WHOLE NUMBER OF AN ANSWER WRITTEN AS TEXT, as its digits: an amount
/// or a volume (their text form is their digits in a string) or a count
/// (a bare number). A node whose text door does not know the `Amount`
/// scalar's own text form yet writes an amount as the bare number, with
/// every digit: that is read here as well. (THE FORM ITSELF, digits in a
/// string always, is held where the type is declared:
/// `psibase::services::tokens::scalar_tests`.)
pub(crate) fn digits(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(digits) => digits.clone(),
        serde_json::Value::Number(number) if number.is_u64() => number.to_string(),
        other => panic!("not a whole number: {other}"),
    }
}

/// The bytes of an answer written as text (a transfer's `data`): the
/// list of their numbers, as the node's text door writes bytes; or their
/// hex digits, as psio's interoperable JSON does.
pub(crate) fn bytes_of(value: &serde_json::Value) -> Vec<u8> {
    match value {
        serde_json::Value::Array(bytes) => bytes
            .iter()
            .map(|b| u8::try_from(b.as_u64().expect("a byte")).expect("a byte"))
            .collect(),
        serde_json::Value::String(hex) => psio::hex::from_hex(hex).expect("hex digits"),
        other => panic!("not bytes: {other}"),
    }
}

/// A tag as an answer has it. In an answer written as text (the `Tag`
/// scalar's JSON form) it is ALWAYS its decimal digits in a string, "0"
/// for none, whatever its size (`psibase::services::tokens::Tag`). A
/// bare JSON number is read here too: a node door that does not know the
/// scalar's text form writes the bare number, with every digit.
fn tag_of(value: &serde_json::Value) -> Tag {
    Tag(match value {
        serde_json::Value::String(digits) => digits.parse().expect("a tag's digits"),
        other => other.as_u64().expect("a tag is a number"),
    })
}

/// WHAT A TEST ASKS OF EACH ENTRY OF A HISTORY: its number, and the
/// transfer where it is one.
pub(crate) const MOVES: &str = "seq transfer { time tokenId from to amount flags memo data by }";

/// A HISTORY'S ANSWER AS THE TESTS READ IT: every connection of entries in
/// it (`history`, `tokenHistory`, asked with [`MOVES`]) with its edges
/// OLDEST FIRST, the entries that are no transfers left out, and each
/// node flat: `seq`, `time`, `tokenId`, the address the funds left as `a`
/// (trustee), `b` (beneficiary), `fromKind`, `fromTag`, the address they
/// are at as `c`, `d`, `toKind`, `toTag`, and `amount`, `flags`, `memo`,
/// `data`, `by`. (The service answers a page in the order it read it,
/// newest first for `last`; `pageInfo` is left as it was answered.)
pub(crate) fn flat(mut reply: serde_json::Value) -> serde_json::Value {
    fn walk(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                let entries = map
                    .get("edges")
                    .and_then(|e| e.as_array())
                    .is_some_and(|edges| {
                        edges.iter().all(|edge| edge["node"].get("seq").is_some())
                    });
                if entries {
                    let mut edges: Vec<serde_json::Value> = map["edges"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|edge| !edge["node"]["transfer"].is_null())
                        .map(|edge| {
                            let (node, t) = (&edge["node"], &edge["node"]["transfer"]);
                            let mut flat = serde_json::json!({
                                "seq": node["seq"], "time": t["time"], "tokenId": t["tokenId"],
                                "a": t["from"]["trustee"], "b": t["from"]["beneficiary"],
                                "fromKind": t["from"]["kind"], "fromTag": t["from"]["tag"],
                                "c": t["to"]["trustee"], "d": t["to"]["beneficiary"],
                                "toKind": t["to"]["kind"], "toTag": t["to"]["tag"],
                                "amount": t["amount"], "flags": t["flags"], "memo": t["memo"],
                                "data": t["data"], "by": t["by"],
                            });
                            if let Some(waited) = t.get("waited") {
                                flat["waited"] = waited.clone();
                            }
                            let mut edge = edge.clone();
                            edge["node"] = flat;
                            edge
                        })
                        .collect();
                    let seq = |edge: &serde_json::Value| -> u64 {
                        digits(&edge["node"]["seq"]).parse().unwrap()
                    };
                    edges.sort_by_key(seq);
                    map.insert("edges".into(), serde_json::Value::Array(edges));
                } else {
                    map.values_mut().for_each(walk);
                }
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut reply);
    reply
}

/// Every account of a test accepts a token (those that exist: the others'
/// actions fail and are nothing), so that the test's claims and set-ups
/// are of accounts that hold the token by its terms. Accepting changes
/// nothing of what arrives: a payment to an account that has only
/// accepted still waits.
pub(crate) fn all_accept(chain: &Chain, token: u32) {
    for name in [
        "alice", "bob", "carol", "dave", "erin", "exchange", "vserver", "shop", "bank", "keeper",
    ] {
        let account = AccountNumber::from_exact(name).unwrap();
        let _ = Wrapper::push_from(chain, account)
            .accept(token)
            .trace
            .error_text();
    }
}

/// What `push` answers for an action whose arguments their types refuse.
const OUT_OF_RANGE: &str = "an argument is outside what its type holds";

/// Plays one action on the chain: what it answered, as the rules say it
/// (`Done`): a created token's number, a transfer's number (nothing where
/// the issuer's service did the transfer and the action answered
/// `Seq::NONE`), how many entries `cleanLog` removed.
fn push(chain: &Chain, sender: Account, action: &Action) -> Result<Done, String> {
    let w = Wrapper::push_from(chain, n(sender));
    let done = |r: ChainEmptyResult| match r.trace.error_text() {
        Some(error) => Err(error),
        None => Ok(Done::Nothing),
    };
    let moved = |r: ChainResult<Seq>| match r.trace.error_text() {
        Some(error) => Err(error),
        None => Ok(match r.get().unwrap() {
            Seq::NONE => Done::Nothing,
            seq => Done::Transfer(seq.0),
        }),
    };
    // The actions take a precision and a memo as types that cannot hold
    // a value out of range, so such an action cannot be sent this way at
    // all; the model must refuse it too, for whatever reason it finds
    // first.
    let text = |memo: String| Memo::new(memo).map_err(|_| OUT_OF_RANGE.to_string());
    match action.clone() {
        Action::Create {
            precision,
            max_issued,
            flags,
            may_proxy,
        } => {
            let precision = Precision::new(precision).map_err(|_| OUT_OF_RANGE.to_string())?;
            // (`create` is `createWith` no settings.)
            let r = if flags == 0 && may_proxy == 0 {
                w.create(precision, Quantity::new(max_issued))
            } else {
                w.createWith(
                    precision,
                    Quantity::new(max_issued),
                    TokenSettings(flags),
                    Proxies(may_proxy),
                )
            };
            match r.trace.error_text() {
                Some(error) => Err(error),
                None => Ok(Done::Token(r.get().unwrap())),
            }
        }
        Action::Mint {
            token,
            amount,
            memo,
        } => moved(w.mint(token, amount.into(), text(memo)?)),
        Action::Burn {
            token,
            amount,
            memo,
        } => moved(w.burn(token, amount.into(), text(memo)?)),
        Action::Transfer {
            token,
            from,
            to,
            amount,
            memo,
            data,
            flags,
            terms,
        } => moved(w.transfer(
            token,
            Address::of(&from),
            Address::of(&to),
            amount.into(),
            text(memo)?,
            data,
            TransferFlags(flags),
            Terms(terms),
        )),
        Action::BaseTransfer {
            token,
            from,
            to,
            amount,
            memo,
            data,
            flags,
            terms,
        } => moved(w.baseTransfer(
            token,
            Address::of(&from),
            Address::of(&to),
            amount.into(),
            text(memo)?,
            data,
            TransferFlags(flags),
            Terms(terms),
        )),
        Action::BaseSetOrder {
            token,
            addr,
            on,
            terms,
        } => done(w.baseSetOrder(token, Address::of(&addr), on, terms.map(Terms))),
        Action::BaseSetOffer { token, kind, terms } => {
            done(w.baseSetOffer(token, Kind(kind), terms.map(Terms)))
        }
        Action::IssuerEvent {
            token,
            from,
            to,
            amount,
            memo,
            data,
        } => moved(w.issuerEvent(
            token,
            Address::of(&from),
            Address::of(&to),
            amount.into(),
            text(memo)?,
            data,
        )),
        Action::SetProxies { token, proxies } => done(w.setProxies(token, Proxies(proxies))),
        Action::GiveUpProxy { token, bits } => done(w.giveUpProxy(token, Proxies(bits))),
        Action::SetHistory { token, on } => done(w.setHistory(token, on)),
        Action::CleanLog { n } => {
            let r = w.cleanLog(n);
            match r.trace.error_text() {
                Some(error) => Err(error),
                None => Ok(Done::Cleaned(r.get().unwrap())),
            }
        }
        Action::Cancel { token, days } => done(w.cancel(token, days)),
        Action::Sweep { token, items } => {
            use tokens_core::actions::SweepItem;
            // (The action takes the rows, the offers, the holders and
            // then the record: a sequence in another order is sent in
            // that order, and the model is played the same.)
            let mut rows = Vec::new();
            let mut offers = Vec::new();
            let mut holders = Vec::new();
            let mut record = false;
            for item in items {
                match item {
                    SweepItem::Row(addr) => rows.push(Address::of(&addr)),
                    SweepItem::Offer { trustee, kind } => offers.push(crate::OfferKey {
                        trustee: n(trustee),
                        kind: Kind(kind),
                    }),
                    SweepItem::Holder(account) => holders.push(n(account)),
                    SweepItem::Record => record = true,
                }
            }
            done(w.sweep(token, rows, offers, holders, record))
        }
        Action::SetOrder {
            token,
            addr,
            on,
            terms,
        } => done(w.setOrder(token, Address::of(&addr), on, terms.map(Terms))),
        Action::Freeze {
            token,
            addr,
            frozen,
        } => done(w.freeze(token, Address::of(&addr), frozen)),
        Action::SetState { token, state } => done(w.setState(token, state as u8)),
        Action::SetOffer { token, kind, terms } => {
            done(w.setOffer(token, Kind(kind), terms.map(Terms)))
        }
        Action::SetTokenConf { token, setting } => {
            done(w.setTokenConf(token, TokenSettings(setting)))
        }
        Action::SetIcon { token, handle } => done(w.setIcon(token, handle)),
        Action::RemoveIcon { token } => done(w.removeIcon(token)),
        Action::Describe {
            token,
            display_name,
            description,
            rim,
        } => done(w.describe(token, display_name, description, rim)),
        Action::SetMark { handle } => done(w.setMark(handle)),
        Action::RemoveMark => done(w.removeMark()),
        Action::NameKind { kind, name } => done(w.nameKind(kind, name)),
        Action::SetHalves { token, a, b } => done(w.setHalves(token, a, b)),
        Action::CreateNamed {
            precision,
            max_issued,
            flags,
            may_proxy,
            name,
        } => {
            let precision = Precision::new(precision).map_err(|_| OUT_OF_RANGE.to_string())?;
            let r = w.createNamed(
                precision,
                Quantity::new(max_issued),
                TokenSettings(flags),
                Proxies(may_proxy),
                crate::TokenName::new(name.number()),
            );
            match r.trace.error_text() {
                Some(error) => Err(error),
                None => Ok(Done::Token(r.get().unwrap())),
            }
        }
        Action::SetName { token, name } => {
            done(w.setName(token, crate::TokenName::new(name.number())))
        }
        Action::Accept { token } => done(w.accept(token)),
        Action::SetHolder {
            token,
            account,
            holder,
        } => done(match holder {
            Some(tokens_core::Holder::Approved) => w.allowHolder(token, n(account)),
            Some(tokens_core::Holder::Rejected) => w.denyHolder(token, n(account)),
            None => w.forgetHolder(token, n(account)),
        }),
    }
}

/// The time of the block an action pushed now runs in (the block being
/// built), in seconds: what the service reads as "now" and as the day.
fn block_seconds(chain: &Chain) -> u32 {
    let status = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .expect("the status row is read")
        .expect("a chain has a status row");
    status.current.time.ticks()
}

/// The events the chain streamed since the last call are the model's: the
/// same events, in the same order, to the same readers. (A transfer's
/// event carries its number: a model that numbers transfers otherwise
/// than the chain fails here at the first transfer.)
fn assert_same_events(chain: &Chain, model: &mut MemLedger, at: usize) -> usize {
    chain.finish_block();
    let emitted: Vec<(Audience, Event)> = chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == events::Kind::Ui as u32)
        .map(|e| {
            let (audience, body) = events::unpack(&e.event).expect("a packed event");
            let (service, event) = events::unpack_body(body).expect("one of this service's events");
            assert_eq!(service, Wrapper::SERVICE.value);
            (audience, event)
        })
        .collect();
    let expected: Vec<(Audience, Event)> = model.take_events();
    if emitted.len() != expected.len() {
        for (i, event) in emitted.iter().enumerate() {
            println!("chain {i}: {event:?}");
        }
        for (i, event) in expected.iter().enumerate() {
            println!("model {i}: {event:?}");
        }
    }
    assert_eq!(emitted.len(), expected.len(), "number of events at {at}");
    for (i, (got, want)) in emitted.iter().zip(&expected).enumerate() {
        assert_eq!(got, want, "event {i} at {at}");
    }
    // How many days were closed here: the caller holds that some are.
    emitted
        .iter()
        .filter(|(_, event)| matches!(event, Event::DayClosed { .. }))
        .count()
}

/// The rows of the transfers that wait on the chain.
pub(crate) fn pending_rows(chain: &Chain) -> Vec<AddressRow> {
    chain
        .open::<_, AddressTable>()
        .get_index_pk()
        .iter()
        .filter(|r| r.kind == kind::WAITING)
        .collect()
}

/// The tags of the transfers that wait on the chain.
fn waiting(chain: &Chain) -> BTreeSet<u64> {
    pending_rows(chain).iter().map(|r| r.tag).collect()
}

/// MODEL == CHAIN, ROW FOR ROW. Every row the model has is on the chain
/// with the same value, and the chain has no row the model lacks: the
/// tokens with their totals and their issuer, every address row, every
/// offer, what issuers recorded for accounts, and the display indexes:
/// what trustees hold, the tokens each account issues, who accepted a
/// token whose issuer sees all.
fn assert_same_rows(chain: &Chain, model: &MemLedger, at: usize) {
    let s = &model.state;

    let tokens: Vec<_> = chain
        .open::<_, TokenTable>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(tokens.len(), s.tokens.len(), "tokens at {at}");
    for row in tokens {
        let t = &s.tokens[&row.id];
        assert_eq!(
            (
                row.precision,
                row.flags,
                row.proxies,
                row.may_proxy,
                row.issuer.value,
                row.max_issued,
                row.cancelled
            ),
            (
                t.precision,
                t.flags,
                t.proxies,
                t.may_proxy,
                t.issuer,
                t.max_issued,
                t.cancelled
            ),
            "token {} at {at}",
            row.id
        );
        // The token's public totals (gofractally/psibase#2470): what the
        // chain counted is what the model counted. (Not the day: the
        // model's clock is its own.)
        assert_eq!(
            (row.transfers, row.volume, row.moves, row.moved, row.holders),
            (
                t.stats.transfers,
                t.stats.volume,
                t.stats.moves,
                t.stats.moved,
                t.stats.holders
            ),
            "the totals of token {} at {at}",
            row.id
        );
    }
    let totals: Vec<_> = chain
        .open::<_, TotalsTable>()
        .get_index_pk()
        .iter()
        .map(|r| (r.token, r.issued, r.retired))
        .collect();
    let expected: Vec<_> = s
        .totals
        .iter()
        .map(|(token, t)| (*token, t.issued, t.retired))
        .collect();
    assert_eq!(totals, expected, "totals at {at}");

    let rows: Vec<_> = chain
        .open::<_, AddressTable>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(rows.len(), s.rows.len(), "address rows at {at}");
    for row in &rows {
        let addr = Addr {
            trustee: row.trustee.value,
            beneficiary: row.beneficiary.value,
            kind: row.kind,
            tag: row.tag,
        };
        let want = s
            .rows
            .get(&(row.token, addr))
            .unwrap_or_else(|| panic!("the chain has a row at {addr:?} at {at}"));
        assert_eq!(
            (row.amount, row.terms, row.orders),
            (want.amount, want.terms, want.orders),
            "{addr:?} at {at}"
        );
    }

    let offers: Vec<_> = chain
        .open::<_, OfferTable>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(offers.len(), s.offers.len(), "offers at {at}");
    for row in offers {
        assert_eq!(
            s.offers.get(&(row.trustee.value, row.token, row.kind)),
            Some(&row.terms),
            "the offer of {} at {at}",
            row.trustee
        );
    }

    // The display index, in the write-only database: exactly the rows
    // whose trustee is not their beneficiary.
    let listed: BTreeSet<(Tid, Addr)> = chain
        .open::<_, ByTrusteeTable>()
        .get_index_pk()
        .iter()
        .map(|r| {
            (
                r.token,
                Addr::tagged(r.trustee.value, r.beneficiary.value, r.kind, r.tag),
            )
        })
        .collect();
    assert_eq!(listed, s.by_trustee, "what trustees hold, at {at}");

    // What issuers recorded for accounts in advance.
    let holders: Vec<_> = chain
        .open::<_, HolderTable>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(holders.len(), s.holders.len(), "holder records at {at}");
    for row in holders {
        let want = s.holders.get(&(row.token, row.account.value)).copied();
        assert_eq!(
            tokens_core::Holder::from_u8(row.holder),
            Some(want),
            "what is recorded for {} at {at}",
            row.account
        );
        assert!(
            want.is_some(),
            "the chain has a record for {} at {at}",
            row.account
        );
    }

    // The tokens each account issues, and who accepted a token whose
    // issuer sees all: display indexes, in the write-only database.
    let issued: BTreeSet<(Account, Tid)> = chain
        .open::<_, IssuedTable>()
        .get_index_pk()
        .iter()
        .map(|r| (r.issuer.value, r.token))
        .collect();
    assert_eq!(issued, s.issued, "the tokens each account issues, at {at}");
    let accepted: BTreeSet<(Tid, Account)> = chain
        .open::<_, AcceptedTable>()
        .get_index_pk()
        .iter()
        .map(|r| (r.token, r.account.value))
        .collect();
    assert_eq!(
        accepted, s.accepted,
        "who accepted a token its issuer sees all of, at {at}"
    );

    // The icons issuers gave their tokens: a handle each.
    let icons: Vec<_> = chain
        .open::<_, IconTable>()
        .get_index_pk()
        .iter()
        .map(|r| (r.token, r.handle))
        .collect();
    let expected: Vec<_> = s
        .icons
        .iter()
        .map(|(token, handle)| (*token, *handle))
        .collect();
    assert_eq!(icons, expected, "the icons of tokens, at {at}");

    // The display data: what issuers say their tokens are, accounts'
    // marks, trustees' names for their kinds of account, and the two
    // tokens a token stands for. Row for row.
    let words: Vec<_> = chain
        .open::<_, WordsTable>()
        .get_index_pk()
        .iter()
        .map(|r| {
            (
                r.token,
                tokens_core::ledger::Words {
                    display_name: r.display_name,
                    description: r.description,
                    rim: r.rim,
                },
            )
        })
        .collect();
    let expected: Vec<_> = s.words.clone().into_iter().collect();
    assert_eq!(words, expected, "what issuers say tokens are, at {at}");
    let marks: BTreeSet<_> = chain
        .open::<_, MarkTable>()
        .get_index_pk()
        .iter()
        .map(|r| (r.issuer.value, r.handle))
        .collect();
    let expected: BTreeSet<_> = s.marks.iter().map(|(a, h)| (*a, *h)).collect();
    assert_eq!(marks, expected, "the marks of accounts, at {at}");
    let kind_names: BTreeSet<_> = chain
        .open::<_, KindNameTable>()
        .get_index_pk()
        .iter()
        .map(|r| ((r.trustee.value, r.kind), r.name))
        .collect();
    let expected: BTreeSet<_> = s.kind_names.clone().into_iter().collect();
    assert_eq!(
        kind_names, expected,
        "trustees' names for their kinds of account, at {at}"
    );
    let halves: Vec<_> = chain
        .open::<_, HalvesTable>()
        .get_index_pk()
        .iter()
        .map(|r| (r.token, (r.a, r.b)))
        .collect();
    let expected: Vec<_> = s.halves.clone().into_iter().collect();
    assert_eq!(halves, expected, "the halves of tokens, at {at}");

    // The names issuers gave their tokens.
    let names: Vec<_> = chain
        .open::<_, NameTable>()
        .get_index_pk()
        .iter()
        .map(|r| {
            (
                r.token,
                tokens_core::name::TokenName::from_number(r.name.value).unwrap(),
            )
        })
        .collect();
    let expected: Vec<_> = s
        .names
        .iter()
        .map(|(token, name)| (*token, *name))
        .collect();
    assert_eq!(names, expected, "the names of tokens, at {at}");

    let settings = chain
        .open::<_, SettingsTable>()
        .get_index_pk()
        .get(&())
        .unwrap();
    assert_eq!(settings.last_token, s.config.last_token);

    // THE HISTORY LOG: every entry under its number, and the three
    // indexes, entry for entry.
    let log = LogRows::read(chain);
    assert_eq!(log.entries, s.log, "the log at {at}");
    assert_eq!(log.by_account, s.by_account, "an account's entries at {at}");
    assert_eq!(
        log.by_account_token, s.by_account_token,
        "an account's entries of a token at {at}"
    );
    assert_eq!(log.by_token, s.by_token, "a token's entries at {at}");
    assert_eq!(log.heads, s.heads, "the heads of the pairs' chains at {at}");

    // A token's days.
    let days: BTreeMap<(Tid, u16), tokens_core::stats::DayTotals> = chain
        .open::<_, DayTable>()
        .get_index_pk()
        .iter()
        .map(|r| {
            (
                (r.token, r.day),
                tokens_core::stats::DayTotals {
                    transfers: r.transfers,
                    volume: r.volume,
                    moves: r.moves,
                    moved: r.moved,
                    holders: r.holders,
                    issued: r.issued,
                    retired: r.retired,
                },
            )
        })
        .collect();
    assert_eq!(days, s.days, "the days of tokens at {at}");
}

/// THE ROWS OF THE HISTORY LOG AS THEY ARE STORED, read from the service
/// database by their keys (`crate::history`'s four tables): the entries
/// by number, and the three indexes.
#[derive(Debug, Default)]
pub(crate) struct LogRows {
    pub entries: BTreeMap<u64, tokens_core::log::Entry>,
    pub by_account: BTreeSet<(Account, u64)>,
    pub by_account_token: BTreeSet<(Account, Tid, u64)>,
    pub by_token: BTreeSet<(Tid, u64)>,
    /// The heads of the pairs' chains: (a, b), a < b, and the number of
    /// the pair's newest transfer.
    pub heads: BTreeMap<(Account, Account), u64>,
    /// Every row of the five tables: (table number, key, value).
    pub raw: Vec<(u16, Vec<u8>, Vec<u8>)>,
}

impl LogRows {
    pub(crate) fn read(chain: &Chain) -> LogRows {
        let mut rows = LogRows::default();
        let be64 = |bytes: &[u8]| u64::from_be_bytes(bytes.try_into().unwrap());
        let be32 = |bytes: &[u8]| u32::from_be_bytes(bytes.try_into().unwrap());
        for table in crate::history::TABLES {
            // (A table's keys: the service, the table, the index 0, then
            // the key's members big-endian.)
            let mut prefix = psio::to_key(&(Wrapper::SERVICE, table));
            prefix.push(0);
            for (key, _) in chain.database_rows(DbId::Service) {
                let Some(rest) = key.strip_prefix(&prefix[..]) else {
                    continue;
                };
                let value = chain.kv_get_bytes(DbId::Service, &key).unwrap();
                rows.raw.push((table, key.clone(), value.clone()));
                match table {
                    100 => {
                        let stored: crate::history::Stored = psio::from_pssz(&value).unwrap();
                        rows.entries.insert(be64(rest), stored.entry().unwrap());
                    }
                    101 => {
                        assert!(value.is_empty(), "an index entry has a value");
                        rows.by_account.insert((be64(&rest[..8]), be64(&rest[8..])));
                    }
                    102 => {
                        assert!(value.is_empty(), "an index entry has a value");
                        rows.by_account_token.insert((
                            be64(&rest[..8]),
                            be32(&rest[8..12]),
                            be64(&rest[12..]),
                        ));
                    }
                    103 => {
                        assert!(value.is_empty(), "an index entry has a value");
                        rows.by_token.insert((be32(&rest[..4]), be64(&rest[4..])));
                    }
                    _ => {
                        // (A pair's head: the number of its newest
                        // transfer, 8 bytes little-endian.)
                        rows.heads.insert(
                            (be64(&rest[..8]), be64(&rest[8..])),
                            u64::from_le_bytes(value[..].try_into().unwrap()),
                        );
                    }
                }
            }
        }
        rows
    }
}

/// THE CHAIN AGREES WITH THE MODEL (gofractally/psibase#2544 for the two
/// notes marked so). One fixed sequence of 900 actions is played on the
/// chain and on the model (tokens-core's ledger in memory): the answer
/// of every action is compared, and every 50 actions everything the two
/// hold and emitted. What each part is there to catch:
///
/// - the answer of every action (taken or refused, and for the same
///   reason): a rule the service applies and the model does not, or the
///   other way round;
/// - every row, total, offer, name and setting (`assert_same_rows`): a
///   write the service makes that the rules do not say, or leaves out;
/// - every event, in order, to the same readers (`assert_same_events`):
///   an event the service does not emit, emits twice, or emits with other
///   numbers. AMONG THEM A DAY'S CLOSE (`DayClosed`): a day ends every 97
///   steps, on the chain, and the model's clock is the chain's at every
///   step (#2544), so both close the same days;
/// - THE NUMBERS: every transfer's number is the chain's sequence, and
///   the model makes the same ones (the block's seconds, then the count
///   of numbers given in the block): the answer of each transfer action,
///   the tag of each waiting transfer and the `seq` of each event are
///   compared, so a model that numbers otherwise fails at the first
///   transfer;
/// - THE LOG, its three indexes and the day rows, entry for entry
///   (`assert_same_rows`), and at the end the chain's log replayed into
///   balances against the address rows.
///
/// THE SEQUENCE IS A FUNCTION OF THE SEED ALONE (#2544). It is printed
/// (`TRACE` lines, shown where the test fails); two runs print the same.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn the_chain_agrees_with_the_model(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let users = [
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("dave"),
    ];
    let exchange = account!("exchange");
    let vserver = account!("vserver");
    // Another service's account, with no part in any token.
    let other = account!("market");
    for account in users.into_iter().chain([exchange, vserver, other]) {
        chain.new_account(account)?;
    }
    let most = tokens_core::MAX_ICON_BYTES as usize;
    let icon_files = [vec![1u8; 10], vec![2u8; most], vec![3u8; most + 1]].map(|bytes| {
        (
            store_file(&chain, other, &bytes).to_bytes(),
            bytes.len() as u64,
        )
    });
    let cast = Cast {
        users: users.map(|a| a.value),
        service: Wrapper::SERVICE.value,
        other: other.value,
        exchange: exchange.value,
        vserver: vserver.value,
        nobody: account!("nobody").value,
        // The chain checks `data` with psio, so the model does too, and
        // some of what is sent is real pjson.
        data: Box::leak(psio::pjson::to_pjson(&7u32).into_boxed_slice()),
        // THE ICONS OF THE SEQUENCE ARE FILES OF THE CHAIN'S STORE: a small
        // one, one of exactly the most an icon may be, and one a byte
        // larger (refused). The same hashes under the other codec, which
        // the sequence also tries, name nothing.
        icons: [icon_files[0].0, icon_files[1].0, icon_files[2].0],
    };

    let mut model = MemLedger {
        service: cast.service,
        valid_data: |data| psio::pjson::lazy::validate(data).is_ok(),
        // The model's content store has what the chain's has.
        files: icon_files.into_iter().collect(),
        ..MemLedger::default()
    };
    model.accounts.extend(cast.users);
    model
        .accounts
        .extend([cast.service, cast.other, cast.exchange, cast.vserver]);

    // PROXIED TOKENS: EVERY ACCOUNT THAT MAY ISSUE A TOKEN IN THE SEQUENCE
    // IS A SERVICE that answers what the model's handler answers
    // (`fuzz::handler`; on the chain the code of `ti-fuzz`, put on each
    // account). The token service's own account is left as it is, and
    // `vserver` is given no code: a token one of those issued and proxied
    // asks an account that has no handler, which is a refusal on both
    // sides, in each side's own words.
    let fuzz_code = wasm_of(&chain, account!("ti-fuzz"));
    for account in users.into_iter().chain([exchange, other]) {
        chain.deploy_service(account, &fuzz_code)?;
        model.issuer_services.insert(account.value, handler());
    }

    // Whatever setting the chain up emitted is not this test's.
    chain.finish_block();
    chain.take_events();

    let mut r = Rng(0x2545_F491_4F6C_DD1D);
    let mut tokens: Vec<Tid> = Vec::new();
    let mut agreed_ok = 0;
    let mut waited = 0;
    let mut offered = 0;
    let mut accepted = 0;
    let mut proxied = false;
    let mut iconed = 0;
    let mut refused = std::collections::BTreeMap::new();
    let mut days_ended = 0;
    let mut days_closed = 0;
    for step in 0..900 {
        // A DAY ENDS, every so often: the next block is a day later. Each
        // token that moved in the day that ended closes it at its next
        // movement (`DayClosed`), on the chain and in the model alike.
        // (The faults: a day that is never closed, closed twice, or closed
        // with other totals than the day's.)
        if step % 97 == 96 {
            chain.start_block_after(MicroSeconds::from_ticks(86_400_000_000));
            days_ended += 1;
        }
        let (sender, action) = if tokens.len() < 3 {
            let owner = cast.users[tokens.len() % 2];
            if step % 2 == 0 || tokens.is_empty() {
                // (The second lets its issuer see all; the third may be
                // proxied in every way.)
                let flags = if tokens.is_empty() {
                    0
                } else {
                    tokens_core::token_flag::ISSUER_SEES_ALL
                };
                let may_proxy = if tokens.len() == 2 {
                    tokens_core::proxy::ALL
                } else {
                    0
                };
                (
                    owner,
                    Action::Create {
                        precision: 4,
                        max_issued: 1_000_000,
                        flags,
                        may_proxy,
                    },
                )
            } else {
                (
                    owner,
                    Action::Mint {
                        token: *tokens.last().unwrap(),
                        amount: 500,
                        memo: String::new(),
                    },
                )
            }
        } else if accepted < tokens.len() * 6 {
            // Everybody accepts each token (a trustee holds only a token
            // it has accepted), and half the users let payments land.
            let token = tokens[accepted / 6];
            let who = accepted % 6;
            accepted += 1;
            let account = cast
                .users
                .into_iter()
                .chain([cast.exchange, cast.vserver])
                .nth(who)
                .unwrap();
            if model.row(token, &Addr::own(account)).is_none() {
                (account, Action::Accept { token })
            } else {
                (
                    account,
                    Action::SetState {
                        token,
                        state: State::Accept,
                    },
                )
            }
        } else if offered < tokens.len() * 2 {
            // The exchange and the resource service publish their offers.
            let token = tokens[offered / 2];
            offered += 1;
            if offered % 2 == 1 {
                (
                    cast.exchange,
                    Action::SetOffer {
                        token,
                        kind: TRADING,
                        terms: Some(EXCHANGE_TERMS),
                    },
                )
            } else {
                (
                    cast.vserver,
                    Action::SetOffer {
                        token,
                        kind: FUEL,
                        terms: Some(FUEL_TERMS),
                    },
                )
            }
        } else if model.state.totals[&tokens[2]].issued == 0 {
            let token = tokens[2];
            (
                model.state.tokens[&token].issuer,
                Action::Mint {
                    token,
                    amount: 500,
                    memo: String::new(),
                },
            )
        } else if !proxied {
            // The third token proxies its transfers from here on.
            proxied = true;
            let token = tokens[2];
            (
                model.state.tokens[&token].issuer,
                Action::SetProxies {
                    token,
                    proxies: tokens_core::proxy::TRANSFER,
                },
            )
        } else if iconed < 4 {
            // EACH TOKEN'S ISSUER SETS AN ICON, the ways the content store
            // answers: a small file (taken), one a byte too large
            // (refused), the same hash as a file of several chunks, which
            // nobody stored (refused), and one of exactly the most an
            // icon may be (taken). What the sequence does to icons from
            // here on starts from these.
            iconed += 1;
            let mut unstored = cast.icons[0];
            unstored[1] = 0x70;
            let (token, handle) = [
                (tokens[0], cast.icons[0]),
                (tokens[1], cast.icons[2]),
                (tokens[1], unstored),
                (tokens[2], cast.icons[1]),
            ][iconed - 1];
            (
                model.state.tokens[&token].issuer,
                Action::SetIcon { token, handle },
            )
        } else {
            match (r.below(4) != 0)
                .then(|| likely_action(&mut r, &cast, &model))
                .flatten()
            {
                Some(chosen) => chosen,
                None => random_action(&mut r, &cast, &tokens),
            }
        };
        // (`sweep` takes the rows, the offers, the holders and then the
        // record: both sides are played that order.)
        let action = match action {
            Action::Sweep { token, mut items } => {
                use tokens_core::actions::SweepItem;
                items.sort_by_key(|item| match item {
                    SweepItem::Row(_) => 0,
                    SweepItem::Offer { .. } => 1,
                    SweepItem::Holder(_) => 2,
                    SweepItem::Record => 3,
                });
                Action::Sweep { token, items }
            }
            other => other,
        };

        // THE SEQUENCE IS THE SEED'S AND NOTHING ELSE'S: the same actions,
        // in the same order, every time this test is run. It is printed
        // (shown where the test fails).
        println!("TRACE {step} {sender} {action:?}");
        // (The time of the block the action runs in: read before it is
        // pushed. See below.)
        let now = block_seconds(&chain);
        let actual = push(&chain, sender, &action);
        // THE MODEL'S CLOCK IS THE CHAIN'S, AT EVERY STEP: the time of the
        // block the action ran in. (It was the model's own, set from the
        // chain only when a cancellation succeeded: the model then saw
        // its day change at that step, closed a day the chain had never
        // been in, and the two disagreed by those events.) A day that
        // ends is then the same day on both sides, and what each emits
        // for it is compared like every other event.
        //
        // THAT TIME IS THE STATUS ROW'S BEFORE THE PUSH. The tester ends
        // the block with each transaction it is pushed, and the status
        // row then names the next block, a second later: read after the
        // push, the clock was a second ahead of what the action saw (a
        // cancellation's deadline, which is made from it, differed by
        // that second; no sequence before had a cancellation that
        // succeeded). Held here, so that a tester that keeps time
        // otherwise fails at once and not by a second somewhere: an
        // action that was pushed moved the clock by exactly one second.
        let after = block_seconds(&chain);
        assert!(
            after == now || after == now + 1,
            "step {step}: the block time went from {now} to {after} over one action"
        );
        // THE MODEL'S BLOCK IS THE CHAIN'S: its time, and the sequence's
        // count from 0 (the tester ends the block with each push, and no
        // service of this chain takes a number when a block starts; if
        // one ever does, the first transfer's number differs here and
        // the count it took goes in place of the 0).
        model.begin_block(now, 0);
        let expected = model.push(sender, &action);
        if let Ok(Done::Transfer(seq)) = &expected {
            let waits = matches!(
                model.state.log.get(seq),
                Some(tokens_core::log::Entry::Transfer { to, .. }) if to.is_pending()
            );
            waited += waits as usize;
        }
        match (&expected, &actual) {
            (Ok(a), Ok(b)) => {
                assert_eq!(a, b, "step {step}: {action:?}");
                agreed_ok += 1;
            }
            (Err(error), Err(text)) => {
                // (Where the issuer is asked and is a plain account, as
                // every issuer of this test is, the refusal on the chain
                // is the node's: the issuer's account has no service to
                // call. The model's word for it is its own.)
                let asked = matches!(
                    error,
                    tokens_core::Error::NotApproved | tokens_core::Error::Refused
                );
                assert!(
                    text == OUT_OF_RANGE || text.contains(error.message()) || asked,
                    "step {step}: {action:?}: {text}"
                );
                *refused.entry(error.message()).or_insert(0usize) += 1;
            }
            _ => {
                panic!("step {step}: {action:?} by {sender}: model {expected:?}, chain {actual:?}")
            }
        }
        if let Ok(Done::Token(id)) = actual {
            // The issuer is the account that created it.
            assert_eq!(
                Wrapper::push(&chain).getToken(id).get()?.unwrap().issuer,
                n(sender)
            );
            if tokens.len() < 6 {
                tokens.push(id);
            }
        }
        if step % 50 == 49 {
            assert_same_rows(&chain, &model, step);
            days_closed += assert_same_events(&chain, &mut model, step);
            for id in &tokens {
                model.check(*id);
            }
        }
    }
    assert_same_rows(&chain, &model, 900);
    days_closed += assert_same_events(&chain, &mut model, 900);
    // THE CHAIN'S LOG REPLAYED GIVES EVERY BALANCE ON THE CHAIN: the
    // entries as they are stored, played into the model's replay, against
    // the address rows and the totals as they are stored.
    let stored = LogRows::read(&chain);
    assert!(
        stored.entries.len() > 100,
        "the log has {} entries",
        stored.entries.len()
    );
    let replayed = MemLedger {
        state: tokens_core::model::State {
            log: stored.entries,
            ..Default::default()
        },
        ..MemLedger::default()
    };
    for id in &tokens {
        let (rows, totals) = replayed.replay(*id);
        let on_chain: BTreeMap<Addr, u64> = chain
            .open::<_, AddressTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == *id && r.amount != 0)
            .map(|r| {
                (
                    Addr::tagged(r.trustee.value, r.beneficiary.value, r.kind, r.tag),
                    r.amount,
                )
            })
            .collect();
        assert_eq!(rows, on_chain, "token {id}: the chain's log replayed");
        if let Some(row) = chain.open::<_, TotalsTable>().get_index_pk().get(id) {
            assert_eq!((totals.issued, totals.retired), (row.issued, row.retired));
        }
    }
    println!(
        "{agreed_ok} actions succeeded on both; {waited} transfers waited; refused: {refused:?}"
    );
    assert!(agreed_ok > 100, "only {agreed_ok} actions succeeded");
    assert!(waited >= 10, "only {waited} transfers waited");
    // Both answers of the content store that refuse an icon were met (so
    // the two sides agreed about the store, and not about nothing).
    for met in [
        tokens_core::Error::IconNotStored,
        tokens_core::Error::IconTooLarge,
    ] {
        assert!(refused.contains_key(met.message()), "never met: {met:?}");
    }
    // The sequence went through days that ended, and tokens closed them
    // (so the comparison above was of something).
    println!("{days_ended} days ended; tokens closed a day {days_closed} times");
    assert!(
        days_ended >= 5 && days_closed >= 5,
        "{days_ended} days ended and a day was closed {days_closed} times"
    );
    let asks = model.asked.len();
    println!("{asks} questions were put to issuers");
    assert!(asks >= 20, "only {asks} questions were put to issuers");
    Ok(())
}

#[psibase::test_case(packages("Tokens"))]
fn reads_for_other_services(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    let carol = account!("carol");
    let dave = account!("dave");
    for account in [alice, bob, carol, dave] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a.create(Precision::new(2).unwrap(), 1000.into()).get()?;
    all_accept(&chain, token);
    a.mint(token, 100.into(), "".into()).get()?;

    // To bob, who has never seen the token: it waits.
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        30.into(),
        "rent".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let waiting: Vec<_> = pending_rows(&chain);
    assert_eq!(waiting.len(), 1);
    // The row holds the amount, the terms and the orders; not the memo.
    assert_eq!(
        (waiting[0].amount, waiting[0].terms, waiting[0].orders),
        (30, terms::WAITING, 0)
    );
    let escrow = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(kind::WAITING),
        tag: Tag(waiting[0].tag),
    };
    assert!(!escrow.tag.is_none());

    let read = Wrapper::push(&chain);
    // A balance is read by its account and by the token's owner (alice
    // owns this token), and by nobody else: not a third account, and not
    // whoever pushes with no particular sender.
    assert_eq!(a.getBalance(token, alice).get()?.value, 70);
    // (The issuer of a token that was not created to let its issuer see
    // all is answered only as a party: not about bob's balance.)
    assert!(a
        .getBalance(token, bob)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not authorized")));
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .getBalance(token, bob)
            .get()?
            .value,
        0
    );
    for stranger in [carol, dave] {
        let refused = Wrapper::push_from(&chain, stranger).getBalance(token, alice);
        assert!(
            refused
                .trace
                .error_text()
                .is_some_and(|e| e.contains("not authorized")),
            "{stranger} read alice's balance"
        );
    }
    let refused = read.getBalance(token, bob);
    assert!(
        refused
            .trace
            .error_text()
            .is_some_and(|e| e.contains("not authorized")),
        "anybody read bob's balance"
    );
    // Bob, who does not own the token, is not told alice's.
    let refused = Wrapper::push_from(&chain, bob).getBalance(token, alice);
    assert!(
        refused
            .trace
            .error_text()
            .is_some_and(|e| e.contains("not authorized")),
        "bob read alice's balance"
    );
    assert!(read.getToken(99).get()?.is_none());
    assert_eq!(read.getOffer(token, alice, Kind(16)).get()?, None);

    // An escrow is read by its two accounts and the token's owner.
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .getEscrow(token, escrow.clone())
            .get()?
            .amount
            .value,
        30
    );
    assert_eq!(a.getEscrow(token, escrow.clone()).get()?.amount.value, 30);
    let refused = Wrapper::push_from(&chain, carol).getEscrow(token, escrow.clone());
    assert!(refused
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not authorized")));

    // Bob accepts: he moves the waiting transfer to his own balance.
    let b = Wrapper::push_from(&chain, bob);
    b.transfer(
        token,
        escrow.clone(),
        Address::own(bob),
        30.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    assert_eq!(b.getBalance(token, bob).get()?.value, 30);
    assert_eq!(pending_rows(&chain).len(), 0);

    // Bob says he accepts the token: the next one lands.
    b.accept(token).get()?;
    b.setState(token, State::Accept as u8).get()?;
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        5.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    assert_eq!(b.getBalance(token, bob).get()?.value, 35);

    // An escrow the token's issuer is no party to: what bob sent carol,
    // which waits for her. The issuer of this token (not created to let
    // its issuer see all) is refused, as any account that is no party.
    b.transfer(
        token,
        Address::own(bob),
        Address::own(carol),
        10.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let waiting: Vec<_> = pending_rows(&chain);
    assert_eq!(waiting.len(), 1);
    let between = Address {
        trustee: bob,
        beneficiary: carol,
        kind: Kind(kind::WAITING),
        tag: Tag(waiting[0].tag),
    };
    assert!(a
        .getEscrow(token, between.clone())
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not authorized")));
    assert_eq!(
        Wrapper::push_from(&chain, carol)
            .getEscrow(token, between.clone())
            .get()?
            .amount
            .value,
        10
    );
    let refused = Wrapper::push_from(&chain, dave).getEscrow(token, between);
    assert!(refused
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not authorized")));

    // `data` has to be pjson, and a tag needs a kind.
    let not_pjson = a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        1.into(),
        "".into(),
        vec![0xff; 5],
        TransferFlags::NONE,
        Terms::NONE,
    );
    assert!(
        not_pjson
            .trace
            .error_text()
            .is_some_and(|e| e.contains("not valid pjson")),
        "{:?}",
        not_pjson.trace.error_text()
    );
    let pjson = psio::pjson::to_pjson(&7u32);
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        1.into(),
        "".into(),
        pjson,
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let bad = Address {
        kind: Kind::NONE,
        tag: Tag(12),
        ..escrow
    };
    let refused = a.getEscrow(token, bad);
    assert!(refused
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not an address")));
    Ok(())
}

/// The stored history as the wallet reads it, on a table that is mostly
/// other accounts' traffic.
///
/// The history query asks for the rows that name an account, newest
/// first, a page at a time. That has to cost what the page costs and not
/// what the table holds: an account with three movements of its own, on a
/// chain where others have made thousands, gets its three. (It did not: an
/// OR over the four account columns read the whole table, and on a chain a
/// few hours old no new account's history could be read at all. The events
/// reader now refuses a query that would visit more than 5,000 rows, so a
/// condition here that is not served from the indexes fails this test
/// instead of passing slowly.)
// `canReceive` (the guide to paying, PAY-12): a payer asks, before it
// pays, what the payment would do on arriving, and the transfer then
// does what was said. Anyone may ask; nothing is changed; it never fails.
#[psibase::test_case(packages("Tokens"))]
fn can_receive_says_beforehand_what_a_transfer_does_on_arriving(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave] = [
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("dave"),
    ];
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a.create(Precision::new(2).unwrap(), 1000.into()).get()?;
    a.mint(token, 100.into(), "".into()).get()?;
    // Asked by somebody who is no party of either address.
    let ask = |to: &Address| {
        Wrapper::push_from(&chain, carol)
            .canReceive(token, Address::own(alice), to.clone())
            .get()
            .unwrap()
    };
    let send = |to: &Address| {
        a.transfer(
            token,
            Address::own(alice),
            to.clone(),
            1.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
    };
    let (FAILS, LANDS, WAITS) = (0u8, 1u8, 2u8);
    let bobs = Address::own(bob);

    // Bob has not accepted the token: it waits.
    let rows = pending_rows(&chain).len();
    assert_eq!(ask(&bobs), WAITS);
    assert_eq!(pending_rows(&chain).len(), rows, "asking made no row");
    send(&bobs).get()?;
    assert_eq!(pending_rows(&chain).len(), rows + 1);
    // Accepted: strangers' deposits wait still, then land, then fail.
    Wrapper::push_from(&chain, bob).accept(token).get()?;
    assert_eq!(ask(&bobs), WAITS);
    Wrapper::push_from(&chain, bob).setState(token, 1).get()?;
    assert_eq!(ask(&bobs), LANDS);
    let rows = pending_rows(&chain).len();
    send(&bobs).get()?;
    assert_eq!(pending_rows(&chain).len(), rows, "it landed");
    Wrapper::push_from(&chain, bob).setState(token, 2).get()?;
    assert_eq!(ask(&bobs), FAILS);
    assert!(send(&bobs).trace.error_text().is_some());

    // An escrow of the sender's own, for an account that rejects the
    // token: a trustee's deposit lands. (What a service pays into when a
    // balance would not take the payment.)
    let held = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(40),
        tag: Tag::NONE,
    };
    assert_eq!(ask(&held), LANDS);
    send(&held).get()?;
    // An account that does not exist, a token that does not, an address
    // that is not one: it fails, and the question itself does not.
    assert_eq!(ask(&Address::own(dave)), FAILS);
    assert_eq!(
        Wrapper::push_from(&chain, carol)
            .canReceive(token + 9, Address::own(alice), bobs.clone())
            .get()?,
        FAILS
    );
    let bad = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind::NONE,
        tag: Tag(9),
    };
    // (Not an address: a tag with no kind.)
    assert_eq!(ask(&bad), FAILS);
    assert_eq!(ask(&Address::own(alice)), FAILS, "an address to itself");
    // NOTHING OF WHETHER THE FUNDS MAY LEAVE: carol holds none. (It would
    // wait: alice has not said that deposits land.)
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .canReceive(token, Address::own(carol), Address::own(alice))
            .get()?,
        WAITS
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens"))]
fn a_new_accounts_history_is_read_from_a_long_table(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // More rows of others' traffic than the reader lets one query visit.
    const OTHERS: usize = 5_400;
    let alice = account!("alice");
    let bob = account!("bob");
    let carol = account!("carol");
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .create(Precision::new(2).unwrap(), 100_000_000.into())
        .get()?;
    all_accept(&chain, token);
    a.mint(token, 50_000_000.into(), "".into()).get()?;
    // A second token, which carol never touches.
    let other = a.create(Precision::new(0).unwrap(), 1_000.into()).get()?;
    all_accept(&chain, other);
    a.mint(other, 10.into(), "".into()).get()?;
    // Both accept the token, so that each transfer is one movement.
    for account in [bob, carol] {
        Wrapper::push_from(&chain, account).accept(token).get()?;
        Wrapper::push_from(&chain, account)
            .setState(token, State::Accept as u8)
            .get()?;
    }

    let send = |to: AccountNumber, amount: u64, memo: &str| {
        a.transfer(
            token,
            Address::own(alice),
            Address::own(to),
            amount.into(),
            Memo::new(memo.into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
    };
    // Bob, who will be in nearly every row of the one token, is sent a
    // little of the other one before all that and again after it. (He has
    // said nothing about that token, so it waits for him: a movement that
    // names him all the same.)
    let rare = |memo: &str| {
        a.transfer(
            other,
            Address::own(alice),
            Address::own(bob),
            1.into(),
            Memo::new(memo.into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
    };
    rare("rare")?;
    // Carol's first movement comes before the others' traffic, her other
    // two after it: a page of her history has to reach across all of it.
    send(carol, 100, "first")?;
    for i in 0..OTHERS {
        send(bob, 1, "")?;
        if i % 200 == 199 {
            chain.finish_block();
        }
    }
    send(carol, 200, "second")?;
    Wrapper::push_from(&chain, carol)
        .transfer(
            token,
            Address::own(carol),
            Address::own(bob),
            50.into(),
            Memo::new("back".into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    rare("rare again")?;
    chain.finish_block();

    // Asked as the account itself, at the token service's own host.
    let history = |user: AccountNumber, args: &str| -> serde_json::Value {
        let login = chain.login(user, Wrapper::SERVICE).unwrap();
        let query = format!(
            "query {{ history(user: \"{user}\"{args}) {{ edges {{ node {{ {MOVES} }} }} pageInfo {{ hasPreviousPage }} }} headBlock }}"
        );
        let reply: serde_json::Value = chain
            .graphql_auth(Wrapper::SERVICE, &query, &login)
            .unwrap();
        assert!(
            reply.get("errors").is_none(),
            "{user}'s history{args}: {reply}"
        );
        flat(reply)["data"].clone()
    };
    let memos = |data: &serde_json::Value| -> Vec<String> {
        data["history"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| edge["node"]["memo"].as_str().unwrap().to_string())
            .collect()
    };

    // Carol's three, in the order they happened, and nothing before them.
    let hers = history(carol, ", last: 25");
    assert_eq!(memos(&hers), ["first", "second", "back"]);
    assert_eq!(hers["history"]["pageInfo"]["hasPreviousPage"], false);
    // The answer says which block it was read at.
    assert!(hers["headBlock"].as_u64().unwrap() > 0, "{hers}");
    // The same of the one token; and of a token she never touched, nothing
    // (which must not cost the table either).
    assert_eq!(
        memos(&history(carol, &format!(", tokenId: {token}, last: 25"))),
        ["first", "second", "back"]
    );
    assert_eq!(
        memos(&history(carol, &format!(", tokenId: {other}, last: 25"))),
        Vec::<String>::new()
    );
    // A page of two is the newest two, with more before it.
    let newest = history(carol, ", last: 2");
    assert_eq!(memos(&newest), ["second", "back"]);
    assert_eq!(newest["history"]["pageInfo"]["hasPreviousPage"], true);

    // Bob is in nearly every row: his page is the newest 25 and stops there.
    let his = history(bob, ", last: 25");
    assert_eq!(his["history"]["edges"].as_array().unwrap().len(), 25);
    assert_eq!(memos(&his).last().map(String::as_str), Some("rare again"));
    assert_eq!(his["history"]["pageInfo"]["hasPreviousPage"], true);
    // His history in the token he barely touched is those two rows, one
    // from before all his others and one from after: read from the index
    // over account and token, whatever he did in other tokens.
    let few = history(bob, &format!(", tokenId: {other}, last: 25"));
    assert_eq!(memos(&few), ["rare", "rare again"]);
    assert_eq!(few["history"]["pageInfo"]["hasPreviousPage"], false);
    // And a page of one of them is the newer, with one before it.
    let newest = history(bob, &format!(", tokenId: {other}, last: 1"));
    assert_eq!(memos(&newest), ["rare again"]);
    assert_eq!(newest["history"]["pageInfo"]["hasPreviousPage"], true);
    Ok(())
}

/// Several actions sent as one transaction.
pub(crate) fn push_together(chain: &Chain, actions: Vec<psibase::Action>) -> TransactionTrace {
    let mut trx = Transaction {
        actions,
        ..Default::default()
    };
    chain.fill_tapos(&mut trx, 10);
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: vec![],
        subjectiveData: None,
    })
}

/// A WAITING TRANSFER'S TAG IS ITS OWN NUMBER: two transfers in ONE
/// transaction wait apart, each to be taken by itself, also two that are
/// alike in everything. (A tag made from the transaction and the
/// transfer's particulars made one row of two alike.)
#[psibase::test_case(packages("Tokens"))]
fn transfers_in_one_transaction_wait_apart_also_when_alike_in_everything(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a.create(Precision::new(0).unwrap(), 1_000.into()).get()?;
    all_accept(&chain, token);
    a.mint(token, 500.into(), "".into()).get()?;

    let to_bob = |amount: u64| {
        Wrapper::pack_from(alice).transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            amount.into(),
            Memo::new("rent".into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
    };
    let waiting = || -> Vec<u64> {
        let mut amounts: Vec<u64> = pending_rows(&chain).iter().map(|row| row.amount).collect();
        amounts.sort_unstable();
        amounts
    };

    // Bob has never seen the token: both wait. Different amounts: apart.
    let trace = push_together(&chain, vec![to_bob(30), to_bob(40)]);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert_eq!(waiting(), [30, 40]);

    // The same amount twice in one transaction: two transfers, two rows,
    // under two numbers of which the second is the larger.
    let trace = push_together(&chain, vec![to_bob(25), to_bob(25)]);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert_eq!(waiting(), [25, 25, 30, 40]);
    let alike: Vec<u64> = pending_rows(&chain)
        .iter()
        .filter(|row| row.amount == 25)
        .map(|row| row.tag)
        .collect();
    assert_eq!(alike.len(), 2);
    assert_eq!(alike[0] + 1, alike[1], "two numbers of one block, in order");
    // (Each number's high half is its block's time.)
    assert!(Seq(alike[0]).seconds() > 0);

    // Each of the first two is taken by itself.
    let rows: Vec<_> = pending_rows(&chain);
    let thirty = rows.iter().find(|row| row.amount == 30).unwrap();
    let from = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(kind::WAITING),
        tag: Tag(thirty.tag),
    };
    Wrapper::push_from(&chain, bob)
        .transfer(
            token,
            from,
            Address::own(bob),
            30.into(),
            Memo::new("".into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    assert_eq!(waiting(), [25, 25, 40]);
    Ok(())
}

/// The stored history records each address whole, its tag too: a transfer
/// that waited is named by its own tag in the entry that ends it, wherever
/// it goes next. (One tag column held the destination's when it had one:
/// passed on to somebody it waits for again, the transfer was recorded
/// under the new tag and could not be linked to the entry that made it.)
#[psibase::test_case(packages("Tokens"))]
fn history_keeps_a_waiting_transfers_own_tag_when_it_is_passed_on(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    let carol = account!("carol");
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a.create(Precision::new(0).unwrap(), 1_000.into()).get()?;
    all_accept(&chain, token);
    a.mint(token, 100.into(), "".into()).get()?;

    // To bob, who has never seen the token: it waits under a tag.
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        30.into(),
        Memo::new("first".into()).unwrap(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let waiting: Vec<_> = pending_rows(&chain);
    assert_eq!(waiting.len(), 1);
    let first_tag = Tag(waiting[0].tag);
    // Bob passes it on to carol without taking it: it waits again, for
    // her, under a tag of its own.
    let from = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(kind::WAITING),
        tag: first_tag.clone(),
    };
    Wrapper::push_from(&chain, bob)
        .transfer(
            token,
            from,
            Address::own(carol),
            30.into(),
            Memo::new("on".into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    let waiting: Vec<_> = pending_rows(&chain);
    assert_eq!(waiting.len(), 1);
    let second_tag = Tag(waiting[0].tag);
    assert_ne!(first_tag, second_tag);
    chain.finish_block();

    let login = chain.login(bob, Wrapper::SERVICE)?;
    let reply: serde_json::Value = chain.graphql_auth(
        Wrapper::SERVICE,
        &format!(
            r#"query {{ history(user: "bob", last: 25) {{ edges {{ node {{ {MOVES} }} }} }} }}"#
        ),
        &login,
    )?;
    assert!(reply.get("errors").is_none(), "{reply}");
    let reply = flat(reply);
    // (A waiting transfer's tag is the number of the transfer that sent it.)
    let numbers: Vec<Tag> = reply["data"]["history"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| tag_of(&edge["node"]["seq"]))
        .collect();
    assert_eq!(numbers, [first_tag, second_tag]);
    let rows: Vec<(String, Tag, Tag)> = reply["data"]["history"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            let node = &edge["node"];
            (
                node["memo"].as_str().unwrap().to_string(),
                tag_of(&node["fromTag"]),
                tag_of(&node["toTag"]),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            // Made: from a balance, which has no tag (0), into the waiting transfer.
            ("first".to_string(), Tag::NONE, first_tag),
            // Ended by being passed on: out of it, under its own tag, into the next.
            ("on".to_string(), first_tag, second_tag),
        ]
    );
    Ok(())
}

/// An account's two lists are connections: read a page at a time, forward
/// (`first`, `after`) and back (`last`, `before`), in the order of the
/// list's key with the token first, each row with its token, a cursor a
/// row's key, and one token's rows by themselves a range of the same key.
/// `mine` is read from the address rows; `heldByMe` from the display
/// index. The account's own only.
#[psibase::test_case(packages("Tokens"))]
fn an_accounts_two_lists_are_read_a_page_at_a_time_in_the_order_of_their_keys(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let memo = |text: &str| Memo::new(text.into()).unwrap();
    let mut tokens = Vec::new();
    for _ in 0..3 {
        let token = a
            .create(Precision::new(4).unwrap(), 1_000_000.into())
            .get()?;
        a.mint(token, 1_000.into(), memo("")).get()?;
        tokens.push(token);
    }
    // Bob accepts the first token and holds 11 of it; 12 and 13 of the
    // second wait for him; alice holds 5 of the second for him in an
    // escrow of her own kind, and 7 of the third.
    b.accept(tokens[0]).get()?;
    b.setState(tokens[0], State::Accept as u8).get()?;
    a.transfer(
        tokens[0],
        Address::own(alice),
        Address::own(bob),
        11.into(),
        memo(""),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        tokens[1],
        Address::own(alice),
        Address::own(bob),
        12.into(),
        memo("a"),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        tokens[1],
        Address::own(alice),
        Address::own(bob),
        13.into(),
        memo("b"),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let kept = |token: u32| {
        Address {
            trustee: alice,
            beneficiary: bob,
            kind: Kind(kind::FIRST_FREE),
            tag: Tag::NONE,
        }
        .pipe(|addr| (token, addr))
    };
    for (token, amount) in [(tokens[1], 5u64), (tokens[2], 7)] {
        a.transfer(
            token,
            Address::own(alice),
            kept(token).1,
            amount.into(),
            memo(""),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    }
    chain.finish_block();

    let ask = |user: AccountNumber, query: &str| -> serde_json::Value {
        let login = chain.login(user, Wrapper::SERVICE).unwrap();
        chain
            .graphql_auth(Wrapper::SERVICE, &format!("query {{ {query} }}"), &login)
            .unwrap()
    };
    let list = |user: AccountNumber, field: &str, args: &str| -> serde_json::Value {
        let reply = ask(
            user,
            &format!(
                "{field}(user: \"{user}\"{args}) {{ edges {{ cursor node {{ tokenId trustee beneficiary kind tag amount terms orders token {{ precision }} }} }} pageInfo {{ hasNextPage hasPreviousPage endCursor startCursor }} }}"
            ),
        );
        assert!(reply.get("errors").is_none(), "{field}{args}: {reply}");
        reply["data"][field].clone()
    };
    let rows = |page: &serde_json::Value| -> Vec<(u64, String, u64, String)> {
        page["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| {
                let node = &edge["node"];
                assert_eq!(
                    node["token"]["precision"], 4,
                    "each row comes with its token"
                );
                (
                    node["tokenId"].as_u64().unwrap(),
                    node["trustee"].as_str().unwrap().to_string(),
                    node["kind"].as_u64().unwrap(),
                    digits(&node["amount"]),
                )
            })
            .collect()
    };
    let more = |page: &serde_json::Value| {
        (
            page["pageInfo"]["hasPreviousPage"] == true,
            page["pageInfo"]["hasNextPage"] == true,
        )
    };
    let row = |token: u32, trustee: &str, kind: u8, amount: u64| {
        (
            token as u64,
            trustee.to_string(),
            kind as u64,
            amount.to_string(),
        )
    };

    // `mine`: everything bob is the beneficiary of, by token, trustee,
    // kind, tag: his own balance, what waits for him, what is held for him.
    let all = rows(&list(bob, "mine", ""));
    assert_eq!(all.len(), 5);
    assert_eq!(all[0], row(tokens[0], "bob", 0, 11));
    // The second token: the two that wait (kind 1) come before the escrow
    // of alice's kind 16, all three hers as trustee; their own order is
    // their tags'.
    let mut waits: Vec<_> = all[1..3].iter().map(|r| r.3.clone()).collect();
    waits.sort();
    assert_eq!(waits, ["12", "13"]);
    assert!(all[1..3]
        .iter()
        .all(|r| r.0 == tokens[1] as u64 && r.1 == "alice" && r.2 == 1));
    assert_eq!(all[3], row(tokens[1], "alice", kind::FIRST_FREE, 5));
    assert_eq!(all[4], row(tokens[2], "alice", kind::FIRST_FREE, 7));
    // His own balance has the own terms and accept; a waiting transfer
    // the waiting terms.
    let page = list(bob, "mine", ", first: 2");
    assert_eq!(
        page["edges"][0]["node"]["terms"],
        terms::OWN | terms::ANYONE_DEPOSITS
    );
    assert_eq!(page["edges"][1]["node"]["terms"], terms::WAITING);
    assert_eq!(
        (rows(&page), more(&page)),
        (all[..2].to_vec(), (false, true))
    );
    // Forward from a cursor, which is the last row's key; back from the end.
    let end = page["pageInfo"]["endCursor"].as_str().unwrap().to_string();
    let page = list(bob, "mine", &format!(", first: 2, after: \"{end}\""));
    assert_eq!(
        (rows(&page), more(&page)),
        (all[2..4].to_vec(), (true, true))
    );
    let page = list(bob, "mine", ", last: 1");
    assert_eq!(
        (rows(&page), more(&page)),
        (all[4..].to_vec(), (true, false))
    );
    let start = page["pageInfo"]["startCursor"]
        .as_str()
        .unwrap()
        .to_string();
    // (No tag is 0 in a cursor: there is no other "none".)
    assert_eq!(start, format!("{}/alice/{}/0", tokens[2], kind::FIRST_FREE));
    let page = list(bob, "mine", &format!(", last: 2, before: \"{start}\""));
    assert_eq!(
        (rows(&page), more(&page)),
        (all[2..4].to_vec(), (true, true))
    );
    // One token's rows are a range of the same key; one trustee's within it.
    assert_eq!(
        rows(&list(bob, "mine", &format!(", tokenId: {}", tokens[1]))),
        all[1..4].to_vec()
    );
    assert_eq!(
        rows(&list(
            bob,
            "mine",
            &format!(", tokenId: {}, trustee: \"bob\"", tokens[0])
        )),
        all[..1].to_vec()
    );
    assert!(rows(&list(
        bob,
        "mine",
        &format!(", tokenId: {}, trustee: \"bob\"", tokens[1])
    ))
    .is_empty());
    assert_eq!(
        rows(&list(
            bob,
            "mine",
            &format!(", tokenId: {}, trustee: \"alice\", last: 1", tokens[1])
        )),
        all[3..4].to_vec()
    );

    // `heldByMe`: what alice is the trustee of for somebody else, by
    // token, beneficiary, kind, tag: the two she sent that wait, and the
    // two escrows. Her own balances are not in it.
    let held = list(alice, "heldByMe", "");
    assert_eq!(rows(&held).len(), 4);
    assert!(held["edges"]
        .as_array()
        .unwrap()
        .iter()
        .all(|edge| edge["node"]["beneficiary"] == "bob" && edge["node"]["trustee"] == "alice"));
    let page = list(
        alice,
        "heldByMe",
        &format!(", tokenId: {}, last: 1", tokens[1]),
    );
    assert_eq!(
        (rows(&page), more(&page)),
        (
            vec![row(tokens[1], "alice", kind::FIRST_FREE, 5)],
            (true, false)
        )
    );
    assert!(rows(&list(bob, "heldByMe", "")).is_empty());
    assert_eq!(
        rows(&list(alice, "mine", "")).len(),
        3,
        "alice's own three balances"
    );

    // One address by its key: for its two accounts (and for the issuer
    // only of a token created to let its issuer see all, which these
    // are not: `the_issuer_is_an_account_and_what_it_may_read_is_fixed_at_creation`).
    let address = |asker: AccountNumber, token: u32, trustee: &str, beneficiary: &str, kind: u8| {
        ask(asker, &format!("address(tokenId: {token}, trustee: \"{trustee}\", beneficiary: \"{beneficiary}\", kind: {kind}, tag: \"0\") {{ amount terms }}"))
    };
    assert_eq!(
        digits(
            &address(bob, tokens[1], "alice", "bob", kind::FIRST_FREE)["data"]["address"]["amount"]
        ),
        "5"
    );
    assert_eq!(
        digits(&address(bob, tokens[0], "bob", "bob", 0)["data"]["address"]["amount"]),
        "11"
    );
    // (Alice issues the token and is no party of bob's balance: refused,
    // as carol is.)
    assert!(
        address(alice, tokens[0], "bob", "bob", 0)["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("permission denied")
    );
    assert!(
        address(carol, tokens[0], "bob", "bob", 0)["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("permission denied")
    );
    assert!(address(bob, tokens[0], "bob", "carol", kind::FIRST_FREE)["data"]["address"].is_null());
    // The unissued address is the issuer's, and is the token's numbers.
    assert_eq!(
        digits(
            &address(alice, tokens[0], "alice", "alice", kind::UNISSUED)["data"]["address"]
                ["amount"]
        ),
        "999000"
    );

    // An offer is public.
    a.setOffer(
        tokens[1],
        Kind(16),
        Some(Terms(terms::DEFAULT | terms::KEEP_ZERO)),
    )
    .get()?;
    let offer = ask(
        carol,
        &format!(
            "offer(tokenId: {}, account: \"alice\", kind: 16)",
            tokens[1]
        ),
    );
    assert_eq!(offer["data"]["offer"], terms::DEFAULT | terms::KEEP_ZERO);

    // Nobody reads another account's lists; a cursor is a key of the list.
    for query in [
        "mine(user: \"alice\") { edges { cursor } }",
        "heldByMe(user: \"alice\") { edges { cursor } }",
    ] {
        let reply = ask(bob, query);
        assert!(
            reply["errors"][0]["message"]
                .as_str()
                .unwrap_or("")
                .starts_with("permission denied"),
            "{query}: {reply}"
        );
    }
    for query in [
        "mine(user: \"bob\", after: \"nope\") { edges { cursor } }",
        "mine(user: \"bob\", first: 1, last: 1) { edges { cursor } }",
        "mine(user: \"bob\", trustee: \"alice\") { edges { cursor } }",
    ] {
        assert!(ask(bob, query).get("errors").is_some(), "{query}");
    }
    Ok(())
}

/// `x.pipe(f)` is `f(x)`.
trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for T {}

fn waiting_tag(chain: &Chain, amount: u64) -> u64 {
    let row = pending_rows(chain)
        .into_iter()
        .find(|row| row.amount == amount)
        .unwrap();
    row.tag
}

/// An order, as an app might put it in a transfer's `data`, and the bytes
/// of its canonical pjson. The wallet's browser script sends these bytes
/// (`ui/e2e/wallet.mjs`, `ORDER_PJSON`): keep the two the same.
const ORDER: &str = r#"{"order":7,"items":[1,2,3],"note":"two of each"}"#;
const ORDER_PJSON: &str =
    "c0006f72646572276974656d73b501020303006e6f74659074776f206f66206561636879f88e0005060511040300";

/// A PUSHED ACTION, WHATEVER IT ANSWERS: its refusal, if it was refused.
/// (A transfer answers its number, most other actions nothing.)
pub(crate) trait Pushed {
    fn error(&self) -> Option<String>;
}
impl Pushed for ChainEmptyResult {
    fn error(&self) -> Option<String> {
        self.trace.error_text()
    }
}
impl<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> Pushed
    for ChainResult<T>
{
    fn error(&self) -> Option<String> {
        self.trace.error_text()
    }
}

/// The action was refused, in words that contain `why`.
#[track_caller]
pub(crate) fn refused(r: impl Pushed, why: &str) {
    let error = r.error().unwrap_or_default();
    assert!(error.contains(why), "{error:?} is not {why:?}");
}

/// The same, for the tests that call it so.
fn failed(r: impl Pushed, words: &str) {
    refused(r, words)
}

/// A transfer's `data` is well-formed pjson, at most 256 bytes: tags,
/// sizes, counts, offsets and depth are checked, and what is not a frame is
/// refused. Whether a frame is the one canonical encoding of its value is
/// NOT checked by this service: psio's encoders write that form, and the
/// check for it (which re-encodes the frame) cost this service 75 KB of
/// code and tables for a blob it stores and never reads. A reader that
/// needs the canonical form checks it.
#[psibase::test_case(packages("Tokens"))]
fn a_transfers_data_is_well_formed_pjson(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .create(Precision::new(2).unwrap(), 1_000_000.into())
        .get()?;
    all_accept(&chain, token);
    a.mint(token, 10_000.into(), "".into()).get()?;
    Wrapper::push_from(&chain, bob).accept(token).get()?;
    Wrapper::push_from(&chain, bob)
        .setState(token, State::Accept as u8)
        .get()?;
    let send = |data: Vec<u8>| {
        a.transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            1.into(),
            "".into(),
            data,
            TransferFlags::NONE,
            Terms::NONE,
        )
    };
    let bytes = |hex: &str| -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    };

    // What the encoders write is canonical, and it is what the wallet's
    // browser script sends.
    let order = psio::pjson_json::from_json(ORDER).unwrap();
    assert_eq!(
        order,
        bytes(ORDER_PJSON),
        "the order's bytes: the browser script sends these"
    );
    assert_eq!(
        psio::pjson_json::from_json("[1,2,3]").unwrap(),
        bytes("b50102030300")
    );
    assert!(psio::pjson::validate(&order).is_ok());

    // Taken: the canonical forms, and other well-formed forms of the same
    // values (what an older psio's encoders wrote for some of them). The
    // strict check refuses the second kind; this service does not make it.
    let canonical = [
        bytes("b50102030300"),
        bytes("b0000000"),
        psio::pjson::to_pjson(&7u32),
        psio::pjson::to_pjson(&vec![1u8, 2, 3]),
        psio::pjson::to_pjson(&Vec::<u32>::new()),
        order,
    ];
    let other_forms = [
        "b0002122230001020300",
        "b70000",
        "70020c",
        "b000212200010200",
        "4007",
    ]
    .map(bytes);
    for data in &canonical {
        assert!(
            psio::pjson::validate(data).is_ok(),
            "{} is not canonical",
            psio::to_hex(data)
        );
    }
    for data in &other_forms {
        assert!(
            psio::pjson::lazy::validate(data).is_ok(),
            "{} is not well formed",
            psio::to_hex(data)
        );
        assert!(
            psio::pjson::validate(data).is_err(),
            "{} passes for canonical",
            psio::to_hex(data)
        );
    }
    let mut taken = 0;
    for data in canonical.iter().chain(&other_forms) {
        let sent = send(data.to_vec());
        assert!(
            sent.trace.error_text().is_none(),
            "{}: {:?}",
            psio::to_hex(data),
            sent.trace.error_text()
        );
        taken += 1;
    }
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .getBalance(token, bob)
            .get()?
            .value,
        taken
    );

    // Refused: what is not a frame at all, a frame cut short, and more
    // than 256 bytes of anything.
    let long = psio::pjson::to_pjson(&vec![7u8; 300]);
    assert!(psio::pjson::lazy::validate(&long).is_ok() && long.len() > 256);
    for (data, what) in [
        (vec![0xff; 5], "bytes that are no frame"),
        (
            bytes(&ORDER_PJSON[..ORDER_PJSON.len() - 8]),
            "the order cut short",
        ),
        (long, "a frame of more than 256 bytes"),
    ] {
        let refused = send(data);
        assert!(refused.trace.error_text().is_some(), "{what} was taken");
    }
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .getBalance(token, bob)
            .get()?
            .value,
        taken
    );
    Ok(())
}

/// The query service answers pql and nothing else (`/pql`, `/pql-schema`):
/// a query compiled by psio's client against the schema the service
/// publishes, answered in PSSZ, and turned back into JSON by the client.
/// The same query sent as TEXT to `/graphql` is answered by the node's
/// virtual door (`http`, which compiles it and asks `/pql`): the same data
/// under the same names, and the same refusals.
#[psibase::test_case(packages("Tokens"))]
fn a_query_sent_as_pql_is_answered_as_the_same_query_sent_as_text(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .create(Precision::new(2).unwrap(), 1_000_000.into())
        .get()?;
    all_accept(&chain, token);
    a.mint(token, 10_000.into(), "".into()).get()?;
    // Two transfers wait for bob, who has said nothing about the token.
    for (amount, memo) in [(30u64, "first"), (40, "second")] {
        a.transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            amount.into(),
            Memo::new(memo.into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    }
    chain.finish_block();

    // As text.
    let text = |user: AccountNumber, query: &str| -> serde_json::Value {
        let login = chain.login(user, Wrapper::SERVICE).unwrap();
        chain.graphql_auth(Wrapper::SERVICE, query, &login).unwrap()
    };
    // As pql: psio's client fetches the schema, compiles the text against
    // it, posts the compiled query and reads the answer. 64-bit integers
    // as JSON numbers, as the text engine writes them. The client is given
    // psibase's own leaf types (an account's name in text is a number on
    // the wire): without them it cannot write an account as an argument.
    let handlers = psibase::schema_handlers();
    let pql = |user: AccountNumber, query: &str| -> serde_json::Value {
        let login = chain.login(user, Wrapper::SERVICE).unwrap();
        let mut client = psio::graphql::Client::plain_json();
        let answer = client
            .graphql::<String>(
                query,
                &psio::graphql::Variables::new(),
                Some(&handlers),
                |post| {
                    let reply = match post {
                        psio::graphql::Post::Schema => chain.get(Wrapper::SERVICE, "/pql-schema"),
                        psio::graphql::Post::Query(body) => chain.post_auth(
                            Wrapper::SERVICE,
                            "/pql",
                            HttpBody {
                                contentType: "application/octet-stream".into(),
                                body: body.to_vec().into(),
                            },
                            &login,
                        ),
                    }
                    .map_err(|error| error.to_string())?;
                    if reply.status != 200 {
                        return Err(format!(
                            "status {}: {}",
                            reply.status,
                            String::from_utf8_lossy(&reply.body)
                        ));
                    }
                    Ok(reply.body.to_vec())
                },
            )
            .unwrap_or_else(|error| panic!("{query}: {error}"));
        serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"))
    };

    // The same data, key for key. Among these: a field one engine renames
    // from the Rust name (`max_issued`), an optional one (`icon`), an
    // argument, a token that does not exist, a list with a hole in it, a
    // record with a computed field, and a connection.
    for (user, query) in [
        (alice, format!("{{ token(tokenId: {token}) {{ id precision flags issuer issued retired maxIssued icon label }} }}")),
        (alice, "{ token(tokenId: 999) { id precision } }".to_string()),
        (alice, format!("{{ tokens(ids: [{token}, 999]) {{ id maxIssued }} headBlock }}")),
        (alice, format!("{{ address(tokenId: {token}, trustee: \"alice\", beneficiary: \"alice\", kind: 0, tag: \"0\") {{ amount terms orders }} offer(tokenId: {token}, account: \"alice\", kind: 16) }}")),
        (
            bob,
            "{ mine(user: \"bob\", first: 1) { edges { cursor node { tokenId trustee beneficiary kind tag amount terms orders token { id maxIssued } } } pageInfo { hasNextPage hasPreviousPage startCursor endCursor } } }".to_string(),
        ),
        (bob, "{ mine(user: \"bob\") { edges { cursor node { tokenId amount } } pageInfo { hasNextPage } } heldByMe(user: \"bob\") { edges { cursor } } }".to_string()),
        (alice, format!("{{ heldByMe(user: \"alice\", tokenId: {token}, last: 1) {{ edges {{ node {{ amount terms }} }} pageInfo {{ hasPreviousPage }} }} issuedTokens(user: \"alice\") {{ edges {{ cursor node {{ id issuer }} }} }} }}")),
    ] {
        let (as_text, as_pql) = (text(user, &query), pql(user, &query));
        assert!(as_text.get("errors").is_none(), "{query}: {as_text}");
        assert!(as_pql.get("errors").is_none(), "{query}: {as_pql}");
        assert!(!as_text["data"].is_null(), "{query}: {as_text}");
        assert_eq!(as_pql["data"], as_text["data"], "{query}");
    }
    // And it is something: the token, by the names a client asks for.
    let seen = pql(
        alice,
        &format!("{{ token(tokenId: {token}) {{ id precision maxIssued icon }} }}"),
    );
    let seen = &seen["data"]["token"];
    assert_eq!(
        (
            seen["id"].as_u64(),
            seen["precision"].as_u64(),
            digits(&seen["maxIssued"]),
            seen["icon"].is_null()
        ),
        (Some(u64::from(token)), Some(2), "1000000".to_string(), true),
        "{seen}"
    );

    // The same refusals. Another account's record, a bad cursor: refused
    // through either door, with the service's own words.
    for (query, words) in [
        (format!("{{ address(tokenId: {token}, trustee: \"alice\", beneficiary: \"alice\", kind: 0, tag: \"0\") {{ amount }} }}"), "permission denied"),
        ("{ mine(user: \"alice\") { edges { cursor } } }".to_string(), "permission denied"),
        ("{ issuedTokens(user: \"alice\") { edges { cursor } } }".to_string(), "permission denied"),
        ("{ mine(user: \"bob\", after: \"nope\") { edges { cursor } } }".to_string(), "not a cursor"),
    ] {
        for (door, answer) in [("text", text(bob, &query)), ("pql", pql(bob, &query))] {
            let said = answer["errors"][0]["message"].as_str().unwrap_or("");
            assert!(said.contains(words), "{door}, {query}: {answer}");
            assert!(!answer.to_string().contains("\"amount\""), "{door}, {query}: {answer}");
        }
    }
    // What is not a compiled query is refused, not answered (1: refused,
    // with why; 2: compiled for other field definitions than this
    // service's).
    let junk = chain.post(
        Wrapper::SERVICE,
        "/pql",
        HttpBody {
            contentType: "application/octet-stream".into(),
            body: b"not a query".to_vec().into(),
        },
    )?;
    assert!(
        matches!(junk.body.first().copied(), Some(1) | Some(2)),
        "{:?}",
        junk.body
    );

    // The history is answered as pql too, as the plugin and the page ask
    // for it: an entry's number, the transfer it is, a cursor that is the
    // entry's number, and the same answer to the text.
    chain.finish_block();
    chain.start_block();
    let mut asked = 0;
    for (user, query) in [
        (bob, format!("query {{ history(user: \"bob\", last: 5) {{ edges {{ cursor node {{ {MOVES} }} }} pageInfo {{ hasPreviousPage hasNextPage startCursor endCursor }} }} headBlock }}")),
        (bob, format!("{{ history(user: \"bob\", tokenId: {token}, first: 1) {{ edges {{ cursor node {{ transfer {{ memo }} }} }} pageInfo {{ hasNextPage }} }} }}")),
        (bob, format!("{{ m0: history(user: \"bob\", tokenId: {token}, last: 1) {{ edges {{ node {{ transfer {{ to memo }} }} }} }} }}")),
        (alice, format!("{{ history(user: \"alice\", tokenId: {token}, last: 3) {{ edges {{ node {{ seq transfer {{ amount memo }} change {{ what whatName value by }} }} }} }} }}")),
    ] {
        let (as_text, as_pql) = (text(user, &query), pql(user, &query));
        assert!(as_pql.get("errors").is_none(), "{query}: {as_pql}");
        assert_eq!(as_pql, as_text, "{query}");
        asked += 1;
    }
    assert_eq!(asked, 4);
    let answered = pql(bob, &format!("{{ history(user: \"bob\", last: 5) {{ edges {{ cursor node {{ {MOVES} }} }} pageInfo {{ hasPreviousPage }} }} }}"));
    // (As it was answered: newest first.)
    let newest_first: Vec<u64> = answered["data"]["history"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| digits(&edge["cursor"]).parse().unwrap())
        .collect();
    assert!(
        newest_first.windows(2).all(|pair| pair[0] > pair[1]),
        "{answered}"
    );
    let seen = flat(answered);
    let edges = seen["data"]["history"]["edges"].as_array().unwrap();
    assert!(edges.len() >= 2, "{seen}");
    let first = &edges[0];
    // A CURSOR IS THE ENTRY'S NUMBER: its digits in text, the same as the
    // node's `seq`.
    assert!(
        first["cursor"]
            .as_str()
            .is_some_and(|cursor| cursor.parse::<u64>().is_ok()),
        "{seen}"
    );
    assert_eq!(first["cursor"], first["node"]["seq"], "{seen}");
    assert_eq!(first["node"]["memo"], "first", "{seen}");
    assert_eq!(
        (
            &first["node"]["a"],
            &first["node"]["d"],
            digits(&first["node"]["amount"])
        ),
        (
            &serde_json::json!("alice"),
            &serde_json::json!("bob"),
            "30".to_string()
        ),
        "{seen}"
    );
    // A time is RFC 3339 text, as a page reads it: the time of the
    // transfer's block, which is the high half of its number.
    let time = first["node"]["time"]
        .as_str()
        .unwrap_or_else(|| panic!("{seen}"));
    assert!(
        time.len() >= 20 && time.as_bytes()[10] == b'T' && time.ends_with('Z'),
        "{time}"
    );
    let seconds = Seq(digits(&first["node"]["seq"]).parse().unwrap()).seconds();
    assert_eq!(time, BlockTime::from_ticks(seconds).to_string(), "{seen}");
    // A page back from a cursor: what comes before it.
    let before = edges[1]["cursor"].as_str().unwrap();
    let back = pql(bob, &format!("{{ history(user: \"bob\", last: 1, before: \"{before}\") {{ edges {{ cursor }} pageInfo {{ hasPreviousPage hasNextPage }} }} }}"));
    assert_eq!(
        back["data"]["history"]["edges"][0]["cursor"], first["cursor"],
        "{back}"
    );
    // A cursor that is no number does not compile into a query: refused,
    // and nothing answered.
    let bad = "{ history(user: \"bob\", last: 1, before: \"nope\") { edges { cursor } } }";
    let answer = text(bob, bad);
    assert!(
        answer["errors"][0]["message"].is_string() && answer["data"]["history"].is_null(),
        "{answer}"
    );
    // The same refusals there: another account's history, and a whole
    // token's history for a token that was not created to show it.
    for query in [
        "{ history(user: \"alice\", last: 5) { edges { cursor } } }".to_string(),
        format!("{{ tokenHistory(user: \"bob\", tokenId: {token}, last: 20) {{ edges {{ cursor }} }} }}"),
        "{ history(user: \"bob\", first: 1, last: 1) { edges { cursor } } }".to_string(),
    ] {
        let (as_text, as_pql) = (text(bob, &query), pql(bob, &query));
        assert!(as_pql["errors"][0]["message"].is_string() && as_pql["data"].to_string().len() < 40, "{query}: {as_pql}");
        assert_eq!(as_pql, as_text, "{query}");
    }

    // The service has no GraphQL door of its own: it publishes its schema
    // (every field, the history among them) and answers pql. Text posted
    // to `/graphql` above was compiled by the node (`http`'s virtual door),
    // which then asked `/pql`; without that door there is nothing there.
    let schema = chain.get(Wrapper::SERVICE, "/pql-schema")?;
    assert_eq!(
        (schema.status, schema.contentType.as_str()),
        (200, "application/octet-stream")
    );
    let has_virtual_graphql = chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2")))
        .unwrap()
        .is_some_and(|row| row.codeHash != [0u8; 32]);
    assert!(
        has_virtual_graphql,
        "these tests need an http package with the virtual /graphql (http+2)"
    );
    let sdl = String::from_utf8_lossy(&chain.get(Wrapper::SERVICE, "/graphql")?.body).to_string();
    for field in [
        "mine(",
        "heldByMe(",
        "address(",
        "offer(",
        "token(",
        "tokens(",
        "issuedTokens(",
        "holder(",
        "holders(",
        "tokenHistory(",
        "headBlock",
        "history(",
        "type Activity ",
        "type Transfer ",
        "ActivityConnectionBySeq",
        "scalar Seq",
        "transfer(",
        "transfers(",
        // The list form of each field that reads one thing by its key.
        "addresses(",
        "tokensStats(",
        "tokensByName(",
        "holderStates(",
    ] {
        assert!(sdl.contains(field), "{field}: {sdl}");
    }
    // The stored acceptances are gone: no field, no type.
    for gone in ["accepted(", "Acceptance"] {
        assert!(!sdl.contains(gone), "{gone}: {sdl}");
    }
    let graphiql = chain.get(Wrapper::SERVICE, "/graphiql.html")?;
    assert!(
        graphiql.status != 200 || !String::from_utf8_lossy(&graphiql.body).contains("GraphiQL"),
        "no GraphiQL page is served"
    );
    Ok(())
}

/// A PUBLISHED PQL SCHEMA IS NO PROMISE THAT IT HOLDS EVERY FIELD. A
/// service on its way from text to pql answers both doors itself, and its
/// own `/graphql` may have fields its schema lacks (this service's query
/// service was one: its queries `history` and `tokenHistory` were text
/// only). The node's virtual `/graphql` (`http`), which compiles text for
/// any service that publishes a schema, must not hide those: a text that
/// does not compile against the schema is the service's own door's to
/// answer, and only a service with no text door is answered with what the
/// compiler said. Seen 2026-12-10 on a chain with such a Tokens: the
/// Wallet's Activity said "Your history could not be loaded" for every
/// account, because `{ history(...) }` was refused as "Cannot query field
/// "history" on type "Query"" by the host and by this door alike.
/// `ti-hold+1` (test-issuers/hold-query) is such a service in small.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_field_only_the_services_own_text_door_has_is_answered_by_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let hold = account!("ti-hold");
    let has_virtual_graphql = chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2")))
        .unwrap()
        .is_some_and(|row| row.codeHash != [0u8; 32]);
    assert!(
        has_virtual_graphql,
        "this test needs an http package with the virtual /graphql (http+2)"
    );
    let text = |service: AccountNumber, query: &str| -> serde_json::Value {
        chain.graphql(service, query).unwrap()
    };

    // It publishes a schema, and the schema does not have `textOnly`.
    let schema = chain.get(hold, "/pql-schema")?;
    assert_eq!(
        (schema.status, schema.contentType.as_str()),
        (200, "application/octet-stream")
    );
    let published = String::from_utf8_lossy(&schema.body).to_string();
    assert!(
        published.contains("both") && !published.contains("textOnly"),
        "the schema is the one this test is about"
    );

    // A field of the schema, as text: answered (through `/pql`, by the node's door).
    assert_eq!(
        text(hold, "{ both(n: 1) }"),
        serde_json::json!({ "data": { "both": 2 } })
    );
    // The field only the service's own text door has: answered by it, alone and beside one the schema has.
    assert_eq!(
        text(hold, "{ textOnly(n: 1) }"),
        serde_json::json!({ "data": { "textOnly": 3 } })
    );
    assert_eq!(
        text(hold, "{ both(n: 5) textOnly(n: 5) }"),
        serde_json::json!({ "data": { "both": 6, "textOnly": 7 } })
    );
    // A field neither has: refused, by the service's own door, as it always was.
    let neither = text(hold, "{ nothing }");
    assert!(
        neither["errors"][0]["message"]
            .as_str()
            .is_some_and(|m| m.contains("nothing"))
            && neither.get("data").is_none_or(|d| d.is_null()),
        "{neither}"
    );

    // A service with NO text door of its own (this one's query service answers pql only): a text its
    // schema does not have is refused here, in the compiler's words, and what is not a GraphQL response
    // (its site's "not found") is not passed on in its place.
    let none = text(Wrapper::SERVICE, "{ nothing }");
    assert!(
        none["errors"][0]["message"]
            .as_str()
            .is_some_and(|m| m.contains("Cannot query field \"nothing\"")),
        "{none}"
    );
    Ok(())
}

/// What this service's MEMORY may be at most: the numbers it had when the
/// limit was set (2026-12-02, the build of that day's head).
///
/// The owner's rule for this service: "the tokens goal of staying under 64k
/// with no growth... the core contract needs limits so we can enforce
/// strict 16 bit address space in the future. That means minimizing dynamic
/// memory allocs whenever possible. If something risks breaking that
/// guarantee then we need to carefully justify it."
///
/// The service does not meet that yet: it declares 17 pages, a megabyte of
/// them the linker's default stack, and its allocator can grow the memory.
/// These limits do not say it is right; they are here so that it cannot get
/// worse unnoticed while it is being made right. **A limit is only ever
/// lowered. To raise one, say in the commit what the bytes are for and why
/// the core contract needs them.** (The psio pin of 2026-12-01 added 75 KB
/// to this service for one check, and nothing said so.)
mod footprint {
    /// Pages of memory the module declares to start with. To become 1.
    pub const PAGES: u64 = 17;
    /// Whether the module may declare no maximum. To become false, with
    /// the maximum equal to the pages it starts with.
    pub const MAY_BE_UNBOUNDED: bool = true;
    /// Places in the code that can grow the memory (`memory.grow`). To
    /// become 0: then the module cannot grow, by construction.
    pub const GROW_SITES: usize = 1;
    // THE BYTES OF DATA ARE NOT LIMITED (the owner removed the limit of
    // 23,000 bytes, 2026-12-18), NOR IS THE WASM'S SIZE (the owner,
    // 2026-12-06: "size guard can be removed for .wasm size"). The test
    // prints the bytes of data, of code and of the whole module, so that
    // the numbers stay in sight.
}

/// The wasm of this service as it is installed on the chain: the bytes that
/// run.
fn installed_wasm(chain: &Chain) -> Vec<u8> {
    wasm_of(chain, Wrapper::SERVICE)
}

/// The wasm installed on `service`'s account: the MODULE, which the row
/// holds compressed (one stream, with the size it inflates to).
pub(crate) fn wasm_of(chain: &Chain, service: AccountNumber) -> Vec<u8> {
    let row: CodeRow = chain
        .kv_get(
            DbId::Native,
            &(CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX, service),
        )
        .unwrap()
        .expect("the service has code");
    let code: CodeByHashRow = chain
        .kv_get(
            DbId::Native,
            &(
                CODE_BY_HASH_TABLE,
                NATIVE_TABLE_PRIMARY_INDEX,
                row.codeHash,
                row.vmType,
                row.vmVersion,
            ),
        )
        .unwrap()
        .expect("the code is stored");
    code.module()
        .expect("the stored code inflates to its module")
}

#[psibase::test_case(packages("Tokens"))]
fn the_action_service_uses_no_more_memory_than_it_did(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use wasmparser::{Operator, Parser, Payload};
    let wasm = installed_wasm(&chain);
    let (mut pages, mut maximum, mut memories) = (0u64, None, 0);
    let (mut code, mut data, mut functions, mut grow_sites) = (0usize, 0usize, 0usize, 0usize);
    for payload in Parser::new(0).parse_all(&wasm) {
        match payload.expect("the installed module parses") {
            Payload::MemorySection(reader) => {
                for memory in reader {
                    let memory = memory.unwrap();
                    memories += 1;
                    pages = memory.initial;
                    maximum = memory.maximum;
                }
            }
            Payload::CodeSectionStart { size, .. } => code = size as usize,
            Payload::DataSection(reader) => data = reader.range().len(),
            Payload::CodeSectionEntry(body) => {
                functions += 1;
                let mut reader = body.get_operators_reader().unwrap().get_binary_reader();
                while !reader.eof() {
                    let mut ahead = reader.clone();
                    match ahead.read_operator() {
                        Ok(operator) => {
                            if matches!(operator, Operator::MemoryGrow { .. }) {
                                grow_sites += 1;
                            }
                            reader = ahead;
                        }
                        // The four wide-arithmetic instructions (0xfc 0x13
                        // to 0x16: 128-bit add and subtract, wide multiply),
                        // which services are built with and this parser's
                        // release does not know. No operands: two bytes.
                        Err(_) => {
                            let (prefix, which) =
                                (reader.read_u8().unwrap(), reader.read_var_u32().unwrap());
                            assert!(
                                prefix == 0xfc && (0x13..=0x16).contains(&which),
                                "an instruction this test cannot read: {prefix:#x} {which:#x}"
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
    println!(
        "tokens action service: {} bytes; code {code}, data {data}, {functions} functions; \
         memory {pages} pages to start, maximum {maximum:?}; {grow_sites} place(s) that can grow it",
        wasm.len()
    );
    assert_eq!(memories, 1);
    assert!(
        pages <= footprint::PAGES,
        "the service declares {pages} pages of memory; it declared {}",
        footprint::PAGES
    );
    assert!(
        footprint::MAY_BE_UNBOUNDED || maximum == Some(pages),
        "the service's memory may grow past what it starts with: maximum {maximum:?}"
    );
    assert!(
        grow_sites <= footprint::GROW_SITES,
        "{grow_sites} places in the service can grow its memory; there were {}",
        footprint::GROW_SITES
    );
    Ok(())
}

/// THE ISSUER IS THE ACCOUNT THAT CREATED THE TOKEN; ACCEPTING IS AN ACT;
/// THE ISSUER'S SAY OVER HOLDERS; THE ISSUER'S RIGHT TO READ, on a chain.
/// The rules are the core's and are tested there (with a mock of an
/// issuer that is a service); this holds the service's binding of them:
/// the actions, the tables, the queries and who each answers.
#[psibase::test_case(packages("Tokens"))]
fn the_issuer_is_an_account_and_what_it_may_read_is_fixed_at_creation(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, carol, dave) = (
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("dave"),
    );
    for account in [alice, bob, carol, dave] {
        chain.new_account(account)?;
    }
    let ask = |user: AccountNumber, query: &str| -> serde_json::Value {
        let login = chain.login(user, Wrapper::SERVICE).unwrap();
        chain
            .graphql_auth(Wrapper::SERVICE, &format!("query {{ {query} }}"), &login)
            .unwrap()
    };
    let refused = |reply: &serde_json::Value, words: &str| {
        reply
            .get("errors")
            .is_some_and(|e| e.to_string().contains(words))
    };
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let c = Wrapper::push_from(&chain, carol);
    let two = Precision::new(2).unwrap();

    // Alice creates two tokens: of the second she may read everything,
    // of the first only what she is a party of. The row names her; there
    // is no NFT; the tokens are in her list, which nobody else is told.
    let unseen = a.create(two, 1_000.into()).get()?;
    let seen = a
        .createWith(
            two,
            1_000.into(),
            TokenSettings::ISSUER_SEES_ALL,
            Proxies::NONE,
        )
        .get()?;
    for (token, flags) in [
        (unseen, TokenSettings::NONE),
        (seen, TokenSettings::ISSUER_SEES_ALL),
    ] {
        let row = Wrapper::push(&chain).getToken(token).get()?.unwrap();
        assert_eq!((row.issuer, row.flags), (alice, flags));
        a.mint(token, 100.into(), "".into()).get()?;
    }
    let listed = ask(alice, "issuedTokens(user: \"alice\") { edges { node { id issuer flags } } pageInfo { hasNextPage } }");
    assert_eq!(
        listed["data"]["issuedTokens"]["edges"],
        serde_json::json!([
            { "node": { "id": unseen, "issuer": "alice", "flags": 0 } },
            { "node": { "id": seen, "issuer": "alice", "flags": TokenSettings::ISSUER_SEES_ALL } },
        ]),
        "{listed}"
    );
    assert_eq!(
        ask(bob, "issuedTokens(user: \"bob\") { edges { cursor } }")["data"]["issuedTokens"]
            ["edges"],
        serde_json::json!([])
    );
    assert!(refused(
        &ask(bob, "issuedTokens(user: \"alice\") { edges { cursor } }"),
        "permission denied"
    ));

    // THE RIGHT TO READ IS FIXED AT CREATION: no action gives it or
    // takes it off.
    for token in [unseen, seen] {
        failed(
            a.setTokenConf(token, TokenSettings::ISSUER_SEES_ALL),
            "fixed when the token is created",
        );
    }

    // ACCEPTING. Bob has not accepted either token: what alice sends him
    // is held under her, and he cannot claim it until he accepts.
    for token in [unseen, seen] {
        a.transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            30.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
        let held = pending_rows(&chain)
            .into_iter()
            .find(|r| r.token == token && r.beneficiary == bob)
            .unwrap();
        let held = Address {
            trustee: alice,
            beneficiary: bob,
            kind: Kind(kind::WAITING),
            tag: Tag(held.tag),
        };
        failed(
            b.transfer(
                token,
                held.clone(),
                Address::own(bob),
                30.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            ),
            "has not accepted this token",
        );
        failed(
            b.setState(token, State::Accept as u8),
            "has not accepted this token",
        );
        b.accept(token).get()?;
        b.transfer(
            token,
            held,
            Address::own(bob),
            30.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
        b.setState(token, State::Accept as u8).get()?;
    }
    // THE ISSUER READS, of the token created to let it: bob's balance (by
    // the action and by the query), the holders, the whole history. Of
    // the other: none of them, though the rows and the events are there.
    assert_eq!(a.getBalance(seen, bob).get()?, 30.into());
    assert!(a
        .getBalance(unseen, bob)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not authorized")));
    assert_eq!(b.getBalance(unseen, bob).get()?, 30.into());
    assert!(c
        .getBalance(seen, bob)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not authorized")));
    let address = |token: u32| {
        format!("address(tokenId: {token}, trustee: \"bob\", beneficiary: \"bob\", kind: 0, tag: \"0\") {{ amount }}")
    };
    assert_eq!(
        digits(&ask(alice, &address(seen))["data"]["address"]["amount"]),
        "30"
    );
    assert!(refused(&ask(alice, &address(unseen)), "permission denied"));
    assert_eq!(
        digits(&ask(bob, &address(unseen))["data"]["address"]["amount"]),
        "30"
    );
    assert!(refused(&ask(carol, &address(seen)), "permission denied"));

    let holders = |user: AccountNumber, token: u32| {
        ask(user, &format!("holders(user: \"{user}\", tokenId: {token}) {{ edges {{ cursor node {{ beneficiary amount }} }} pageInfo {{ hasNextPage }} }}"))
    };
    let listed: Vec<(String, String, String)> = holders(alice, seen)["data"]["holders"]["edges"]
        .as_array()
        .expect("the holders")
        .iter()
        .map(|edge| {
            (
                edge["cursor"].as_str().unwrap().to_string(),
                edge["node"]["beneficiary"].as_str().unwrap().to_string(),
                digits(&edge["node"]["amount"]),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("alice".to_string(), "alice".to_string(), "70".to_string()),
            ("bob".to_string(), "bob".to_string(), "30".to_string()),
        ]
    );
    assert!(refused(
        &holders(alice, unseen),
        "created to let its issuer see all"
    ));
    assert!(refused(
        &holders(bob, seen),
        "created to let its issuer see all"
    ));
    // (Nothing is listed for a token whose issuer does not see all.)
    assert!(chain
        .open::<_, AcceptedTable>()
        .get_index_pk()
        .iter()
        .all(|row| row.token == seen));

    // THE ISSUER'S LIST OF EVERY TRANSFER OF ITS TOKEN is kept only from
    // the moment its issuer turns it on (`setHistory`), and only for a
    // token created to let its issuer see all. Until then `tokenHistory`
    // is refused, in words that say how to turn it on.
    let token_history = |user: AccountNumber, token: u32| {
        ask(user, &format!("tokenHistory(user: \"{user}\", tokenId: {token}, last: 20) {{ edges {{ node {{ seq transfer {{ memo }} change {{ whatName }} }} }} }}"))
    };
    assert!(refused(
        &token_history(alice, seen),
        "this token keeps no history for its issuer: its issuer turns that on with setHistory"
    ));
    failed(
        a.setHistory(unseen, true),
        "only a token created to let its issuer see all keeps a history for its issuer",
    );
    failed(
        b.setHistory(seen, true),
        "only the token's owner may do this",
    );
    failed(
        a.setTokenConf(seen, TokenSettings::KEEPS_HISTORY),
        "this setting is turned on and off with setHistory",
    );
    a.setHistory(seen, true).get()?;
    assert_eq!(
        a.getToken(seen).get()?.unwrap().flags,
        TokenSettings::ISSUER_SEES_ALL | TokenSettings::KEEPS_HISTORY
    );

    // A movement between bob and carol, in each token. Alice is a party
    // of neither.
    for token in [unseen, seen] {
        c.accept(token).get()?;
        c.setState(token, State::Accept as u8).get()?;
        b.transfer(
            token,
            Address::own(bob),
            Address::own(carol),
            5.into(),
            "between us".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    }
    chain.finish_block();
    // The live events: alice is in the audience of the one whose token
    // lets her see all, and not of the other.
    let streamed: Vec<(Audience, Event)> = chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == events::Kind::Ui as u32)
        .map(|e| {
            let (audience, body) = events::unpack(&e.event).unwrap();
            (audience, events::unpack_body(body).unwrap().1)
        })
        .collect();
    for (token, told) in [(unseen, false), (seen, true)] {
        let (audience, _) = streamed
            .iter()
            .rev()
            .find(|(_, e)| matches!(e, Event::Transferred { token: t, memo, .. } if *t == token && memo == "between us"))
            .unwrap();
        assert_eq!(audience.includes(Some(alice.value)), told, "token {token}");
        assert!(
            audience.includes(Some(bob.value))
                && audience.includes(Some(carol.value))
                && !audience.includes(Some(dave.value))
        );
        let (audience, _) = streamed
            .iter()
            .rev()
            .find(|(_, e)| matches!(e, Event::Accepted { token: t, account, .. } if *t == token && *account == carol.value))
            .unwrap();
        assert_eq!(
            audience.includes(Some(alice.value)),
            told,
            "the acceptance, token {token}"
        );
    }
    // THE TOKEN'S HISTORY: the issuer of the token that sees all reads
    // every entry made SINCE IT TURNED THE HISTORY ON, whoever's: the
    // change that turned it on, carol's acceptance is no entry, and the
    // movement between bob and carol, of which alice is no party.
    // Nothing from before (the 100 minted, the 30 sent to bob).
    let all = token_history(alice, seen);
    assert!(all.get("errors").is_none(), "{all}");
    let listed: Vec<String> = all["data"]["tokenHistory"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| match e["node"]["transfer"]["memo"].as_str() {
            Some(memo) => format!("transfer:{memo}"),
            None => format!(
                "change:{}",
                e["node"]["change"]["whatName"].as_str().unwrap()
            ),
        })
        .collect();
    // (Newest first.)
    assert_eq!(listed, ["transfer:between us", "change:historyOn"], "{all}");
    assert!(refused(
        &token_history(alice, unseen),
        "created to let its issuer see all"
    ));
    assert!(refused(
        &token_history(bob, seen),
        "created to let its issuer see all"
    ));
    // Turned off: refused again, and what was listed stays (it is read
    // again when the history is turned back on, with the two changes).
    a.setHistory(seen, false).get()?;
    assert!(refused(
        &token_history(alice, seen),
        "this token keeps no history for its issuer"
    ));
    a.setHistory(seen, true).get()?;
    let again = token_history(alice, seen);
    assert_eq!(
        again["data"]["tokenHistory"]["edges"]
            .as_array()
            .map(Vec::len),
        Some(4),
        "{again}"
    );
    // (Bob reads that movement in his own history, of either token.)
    let own = ask(
        bob,
        &format!(
            "history(user: \"bob\", tokenId: {unseen}, last: 5) {{ edges {{ node {{ transfer {{ memo }} }} }} }}"
        ),
    );
    assert!(own.to_string().contains("between us"), "{own}");

    // THE ISSUER'S SAY is the proxy of `accept`: a token keeps it only if
    // it was created with it (and then keeps its issuer's rights and lets
    // it see all). A plain token is open to all: nothing is recorded.
    failed(a.denyHolder(unseen, dave), "open to all");
    let unseeing = a
        .createWith(two, 1_000.into(), TokenSettings::NONE, Proxies::ACCEPT)
        .trace
        .error_text();
    assert!(
        unseeing
            .as_deref()
            .is_some_and(|e| e.contains("a proxied token keeps")),
        "{unseeing:?}"
    );
    let chosen = a
        .createWith(
            two,
            1_000.into(),
            TokenSettings::ISSUER_SEES_ALL,
            Proxies::ACCEPT,
        )
        .get()?;
    // Rejected in advance, dave cannot accept; only the issuer records
    // it; he and the issuer are told what is recorded.
    failed(b.denyHolder(chosen, dave), "only the token's owner");
    a.denyHolder(chosen, dave).get()?;
    let d = Wrapper::push_from(&chain, dave);
    failed(d.accept(chosen), "the issuer has rejected this account");
    let recorded = |user: AccountNumber| {
        ask(
            user,
            &format!("holder(tokenId: {chosen}, account: \"dave\")"),
        )
    };
    // (`HolderState`: its name in an answer written as text.)
    assert_eq!(recorded(dave)["data"]["holder"], "rejected");
    assert_eq!(recorded(alice)["data"]["holder"], "rejected");
    assert!(refused(&recorded(bob), "permission denied"));
    a.forgetHolder(chosen, dave).get()?;
    assert_eq!(
        chain.open::<_, HolderTable>().get_index_pk().iter().count(),
        0,
        "a record taken away is a row removed"
    );
    // The issuer approves its holders (`accept` is proxied): alice is a
    // plain account, with no service to ask, so she runs an allow-list.
    // Dave, with nothing recorded, is refused (the call to her account
    // cannot be made). (An issuer that IS a service answering is in
    // `an_issuers_service_approves_who_holds_its_token`.)
    failed(
        b.setProxies(chosen, Proxies::ACCEPT),
        "only the token's owner",
    );
    a.setProxies(chosen, Proxies::ACCEPT).get()?;
    assert!(
        d.accept(chosen).trace.error_text().is_some(),
        "an account nobody approved accepted"
    );
    assert!(chain
        .open::<_, AddressTable>()
        .get_index_pk()
        .iter()
        .all(|r| !(r.token == chosen && r.beneficiary == dave)));
    a.allowHolder(chosen, dave).get()?;
    d.accept(chosen).get()?;
    // Open to all, for good: the right is given up, nothing more is
    // recorded, and it cannot be taken back.
    a.giveUpProxy(chosen, Proxies::ACCEPT).get()?;
    failed(a.setProxies(chosen, Proxies::ACCEPT), "may not proxy");
    failed(a.denyHolder(chosen, carol), "open to all");
    let row = Wrapper::push(&chain).getToken(chosen).get()?.unwrap();
    assert_eq!(
        (row.flags, row.proxies, row.may_proxy),
        (TokenSettings::ISSUER_SEES_ALL, Proxies::NONE, Proxies::NONE)
    );
    c.accept(chosen).get()?;
    Ok(())
}

// One address's activity: the movements in and out of ONE address of a
// token are in the history of each of its two accounts, with both
// addresses whole (kind and tag, a tag above 2^63 exactly), and in
// nobody else's. `history` itself takes no address: a page keeps the
// rows of the address it shows.
#[psibase::test_case(packages("Tokens"))]
fn one_addresss_movements_are_in_its_accounts_history_and_no_one_elses(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .create(Precision::new(2).unwrap(), 100_000_000.into())
        .get()?;
    all_accept(&chain, token);
    a.mint(token, 1_000_000.into(), "".into()).get()?;
    Wrapper::push_from(&chain, bob).accept(token).get()?;
    Wrapper::push_from(&chain, bob)
        .setState(token, State::Accept as u8)
        .get()?;
    let memo = |text: &str| Memo::new(text.into()).unwrap();

    // An account alice names herself: "savings", whose tag is the name's
    // 64-bit code.
    let tag = Tag::of_name("savings").unwrap();
    let savings = Address {
        trustee: alice,
        beneficiary: alice,
        kind: Kind(kind::FIRST_FREE),
        tag,
    };
    // And one she numbers, with a number above what a SIGNED 64-bit
    // number holds (half of all tags are: every hash, most names).
    let high = Tag(0xf000_0000_0000_0007);
    let numbered = Address {
        tag: high,
        ..savings
    };
    // An account bob keeps for alice (bob is its trustee): bob puts funds
    // there himself, which lands whatever alice has said.
    let kept = Address {
        trustee: bob,
        beneficiary: alice,
        kind: Kind(kind::FIRST_FREE),
        tag: Tag::NONE,
    };
    let b = Wrapper::push_from(&chain, bob);

    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        5_000.into(),
        memo("to bob"),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        savings.clone(),
        300.into(),
        memo("save"),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    b.transfer(
        token,
        Address::own(bob),
        kept.clone(),
        70.into(),
        memo("kept for alice"),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        savings.clone(),
        200.into(),
        memo("save more"),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    // All of it: an account made by putting funds into it gives them back
    // only in full unless its holder offered it otherwise.
    a.transfer(
        token,
        savings.clone(),
        Address::own(alice),
        500.into(),
        memo("take out"),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        numbered,
        40.into(),
        memo("numbered"),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    chain.finish_block();

    let ask = |asker: AccountNumber, args: &str| -> serde_json::Value {
        let login = chain.login(asker, Wrapper::SERVICE).unwrap();
        let query = format!("query {{ history({args}) {{ edges {{ node {{ {MOVES} }} }} }} }}");
        flat(
            chain
                .graphql_auth(Wrapper::SERVICE, &query, &login)
                .unwrap(),
        )
    };
    let refused = |reply: &serde_json::Value| {
        reply["errors"][0]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    // THE MOVEMENTS OF ONE ADDRESS, out of an account's history of the
    // token: the entries whose source or destination is that address
    // (trustee, beneficiary, kind and tag, all four), oldest first.
    let of = |reply: &serde_json::Value, trustee: &str, beneficiary: &str, kind: u8, tag: Tag| {
        assert!(reply.get("errors").is_none(), "refused: {reply}");
        let at = |node: &serde_json::Value, t: &str, b: &str, k: &str, g: &str| {
            node[t] == trustee
                && node[b] == beneficiary
                && node[k].as_u64() == Some(kind as u64)
                && tag_of(&node[g]) == tag
        };
        reply["data"]["history"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| &e["node"])
            .filter(|node| {
                at(node, "a", "b", "fromKind", "fromTag") || at(node, "c", "d", "toKind", "toTag")
            })
            .cloned()
            .collect::<Vec<serde_json::Value>>()
    };
    let memos = |rows: &[serde_json::Value]| -> Vec<String> {
        rows.iter()
            .map(|node| node["memo"].as_str().unwrap().to_string())
            .collect()
    };
    let hers = ask(
        alice,
        &format!(r#"user: "alice", tokenId: {token}, last: 50"#),
    );

    // The account she named: its three movements and no other of hers.
    assert_eq!(
        memos(&of(&hers, "alice", "alice", kind::FIRST_FREE, tag)),
        ["save", "save more", "take out"]
    );
    // THE ONE SHE NUMBERED ABOVE 2^63: ITS TAG IS READ BACK EXACTLY.
    let found = of(&hers, "alice", "alice", kind::FIRST_FREE, high);
    assert_eq!(memos(&found), ["numbered"]);
    assert_eq!(
        (tag_of(&found[0]["fromTag"]), tag_of(&found[0]["toTag"])),
        (Tag::NONE, high)
    );
    // In an answer written as text a tag is its decimal digits, all of
    // them.
    assert_eq!(
        found[0]["toTag"].to_string().trim_matches('"'),
        "17293822569102704647"
    );
    // Her own balance: what left it and what came to it, the mint among them.
    assert_eq!(
        memos(&of(&hers, "alice", "alice", 0, Tag::NONE)),
        ["", "to bob", "save", "save more", "take out", "numbered"]
    );
    // What bob keeps for her is in her history, and in bob's as its trustee.
    assert_eq!(
        memos(&of(&hers, "bob", "alice", kind::FIRST_FREE, Tag::NONE)),
        ["kept for alice"]
    );
    let his = ask(bob, &format!(r#"user: "bob", tokenId: {token}, last: 50"#));
    assert_eq!(
        memos(&of(&his, "bob", "alice", kind::FIRST_FREE, Tag::NONE)),
        ["kept for alice"]
    );
    // And nothing of hers that he is no party of.
    assert!(of(&his, "alice", "alice", kind::FIRST_FREE, tag).is_empty());

    // Nobody else: carol has no entry of it, and is refused alice's history.
    let hers_too = ask(
        carol,
        &format!(r#"user: "carol", tokenId: {token}, last: 50"#),
    );
    assert!(
        hers_too["data"]["history"]["edges"]
            .as_array()
            .is_some_and(Vec::is_empty),
        "{hers_too}"
    );
    let as_alice = ask(
        carol,
        &format!(r#"user: "alice", tokenId: {token}, last: 50"#),
    );
    assert!(
        refused(&as_alice).starts_with("permission denied"),
        "{as_alice}"
    );
    // `history` TAKES NO ADDRESS AND NO FILTER: the arguments are not the
    // schema's, and a query that gives one is refused whole.
    for gone in [
        r#"address: {trustee: "alice", beneficiary: "alice", kind: 0, tag: "0"}"#,
        r#"withoutTrustee: "bob""#,
        "withoutKind: 16",
        "kind: 0",
    ] {
        let reply = ask(
            alice,
            &format!(r#"user: "alice", tokenId: {token}, {gone}, last: 5"#),
        );
        assert!(
            !refused(&reply).is_empty() && reply["data"]["history"].is_null(),
            "{gone}: {reply}"
        );
    }
    Ok(())
}

/// The actions of a transaction that are calls to the `merkle` service's
/// `emit`: its merkle events. (A history event and a UI event go to the
/// node directly and are no action.)
fn merkle_events(trace: &TransactionTrace) -> usize {
    fn count(action: &ActionTrace) -> usize {
        let here = (action.action.service == account!("merkle")
            && action.action.method == MethodNumber::from("emit")) as usize;
        here + action
            .inner_traces
            .iter()
            .map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(inner) => count(inner),
                _ => 0,
            })
            .sum::<usize>()
    }
    trace.action_traces.iter().map(count).sum()
}

/// A MERKLE EVENT ON THE CHAIN: emitted for a transfer that asks, for
/// one that sets a standing order, and for every transfer out of a row
/// with a standing order; and for no other.
#[psibase::test_case(packages("Tokens"))]
fn a_transfer_is_proven_by_a_merkle_event_when_its_flags_or_the_row_it_leaves_say_so(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let token = a.create(Precision::new(0).unwrap(), 1_000.into()).get()?;
    all_accept(&chain, token);
    a.mint(token, 500.into(), "".into()).get()?;
    let memo = |text: &str| Memo::new(text.into()).unwrap();
    let to_bob = |flags: u8| {
        a.transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            10.into(),
            memo("m"),
            vec![],
            TransferFlags(flags),
            Terms::NONE,
        )
    };
    let proven = |result: ChainResult<Seq>| -> usize {
        assert!(result.trace.error.is_none(), "{:?}", result.trace.error);
        merkle_events(&result.trace)
    };

    assert_eq!(proven(to_bob(0)), 0);
    assert_eq!(proven(to_bob(flag::PROVE)), 1);
    // THE SENDER OF A TRANSFER THAT WAITS HAS ITS ACCEPTANCE PROVEN: two
    // actions in one transaction, the transfer and then its standing
    // order on the temporary escrow, whose address it learns from the
    // transfer's event (here: read back). Bob asks, so all three wait.
    let waiting = pending_rows(&chain);
    assert_eq!(waiting.len(), 2);
    let escrow_of = |row: &AddressRow| Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(kind::WAITING),
        tag: Tag(row.tag),
    };
    a.setOrder(token, escrow_of(&waiting[0]), true, None)
        .get()?;
    let rows = pending_rows(&chain);
    assert_eq!(
        (rows[0].orders, rows[1].orders),
        (orders::TRUSTEE_PROVES, 0)
    );
    // Bob accepts, asking for nothing: proven, by alice's order.
    assert_eq!(
        proven(b.transfer(
            token,
            escrow_of(&waiting[0]),
            Address::own(bob),
            10.into(),
            memo("thanks"),
            vec![],
            TransferFlags::NONE,
            Terms::NONE
        )),
        1
    );
    // The other, with no order on it: not proven.
    assert_eq!(
        proven(b.transfer(
            token,
            escrow_of(&waiting[1]),
            Address::own(bob),
            10.into(),
            memo(""),
            vec![],
            TransferFlags::NONE,
            Terms::NONE
        )),
        0
    );
    // An order on a balance covers every transfer out of it, until it is
    // withdrawn. Nobody but a party sets one.
    let refused = a.setOrder(token, Address::own(bob), true, None);
    assert!(refused
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not authorized")));
    b.setOrder(token, Address::own(bob), true, None).get()?;
    let back = |flags: u8| {
        b.transfer(
            token,
            Address::own(bob),
            Address::own(alice),
            1.into(),
            memo(""),
            vec![],
            TransferFlags(flags),
            Terms::NONE,
        )
    };
    assert_eq!(proven(back(0)), 1);
    b.setOrder(token, Address::own(bob), false, None).get()?;
    assert_eq!(proven(back(0)), 0);
    // Flags that are none are refused.
    let bad = to_bob(4);
    assert!(bad
        .trace
        .error_text()
        .is_some_and(|e| e.contains("no such transfer flags")));
    Ok(())
}

/// MEMO AND DATA ARE IN THE TRANSFER'S LOG ROW AND IN NO OTHER ROW, of any
/// table in any database this service writes. A transfer that waits, one
/// that opens an escrow, one that lands, a mint and a burn each carry a
/// marker memo and marker data; every row this service has, in the main
/// state and in the write-only database, is then searched for both: they
/// are in the rows of the log (`crate::history`, table 100), once for
/// each transfer, and nowhere else. A transfer that waits and is
/// accepted is two entries, each with its own memo: the waiting row
/// reads the first by its tag (`AddressRow.transfer`), and the entry
/// that ends it names the one that sent it (`Transfer.waited`).
#[psibase::test_case(packages("Tokens"))]
fn memo_and_data_are_in_the_log_row_and_in_no_other(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let token = a.create(Precision::new(0).unwrap(), 1_000.into()).get()?;
    all_accept(&chain, token);
    const MARK: &str = "MARKER-MEMO-7f3a";
    // pjson of a string: the marker is in the bytes as it is.
    let data = psio::pjson::to_pjson(&"MARKER-DATA-91c2".to_string());
    assert!(data.windows(16).any(|w| w == b"MARKER-DATA-91c2"));
    let mark = || Memo::new(MARK.into()).unwrap();
    a.mint(token, 500.into(), mark()).get()?;
    Wrapper::push_from(&chain, carol).accept(token).get()?;
    Wrapper::push_from(&chain, carol)
        .setState(token, State::Accept as u8)
        .get()?;
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        30.into(),
        mark(),
        data.clone(),
        TransferFlags(flag::PROVE),
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        Address::own(carol),
        5.into(),
        mark(),
        data.clone(),
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let pocket = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(20),
        tag: Tag(7),
    };
    a.transfer(
        token,
        Address::own(alice),
        pocket,
        5.into(),
        mark(),
        data.clone(),
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.burn(token, 5.into(), mark()).get()?;

    // EVERY ROW THIS SERVICE HAS, in the main state and in the write-only
    // database, by its key: the log's rows (table 100) apart from all
    // the others.
    let own = psio::to_key(&Wrapper::SERVICE);
    let log_table = psio::to_key(&(Wrapper::SERVICE, 100u16));
    let (mut log_rows, mut other_rows): (Vec<Vec<u8>>, Vec<Vec<u8>>) = (Vec::new(), Vec::new());
    for db in [DbId::Service, DbId::WriteOnly] {
        for (key, _) in chain.database_rows(db) {
            if !key.starts_with(&own) {
                continue;
            }
            let mut row = chain.kv_get_bytes(db, &key).unwrap();
            // (The key too: nothing of a memo is in a key.)
            row.extend_from_slice(&key);
            if db == DbId::Service && key.starts_with(&log_table) {
                log_rows.push(row);
            } else {
                other_rows.push(row);
            }
        }
    }
    let has = |row: &[u8], marker: &[u8]| row.windows(marker.len()).any(|w| w == marker);
    assert!(
        other_rows.len() >= 20,
        "only {} rows were read",
        other_rows.len()
    );
    for row in &other_rows {
        assert!(!has(row, MARK.as_bytes()), "a row holds the memo: {row:?}");
        assert!(
            !has(row, b"MARKER-DATA-91c2"),
            "a row holds the data: {row:?}"
        );
    }
    // IN THE LOG: the memo once for each of the five movements (the mint,
    // the three transfers, the burn), the data once for each of the three
    // transfers that carried it.
    assert_eq!(
        log_rows
            .iter()
            .filter(|row| has(row, MARK.as_bytes()))
            .count(),
        5
    );
    assert_eq!(
        log_rows
            .iter()
            .filter(|row| has(row, b"MARKER-DATA-91c2"))
            .count(),
        3
    );
    // The waiting row is there, and is ten bytes of value beside its key.
    let waiting = pending_rows(&chain);
    assert_eq!(waiting.len(), 1);
    assert_eq!(
        (waiting[0].amount, waiting[0].terms, waiting[0].orders),
        (30, terms::WAITING, 0)
    );
    let tag = Tag(waiting[0].tag);

    // THE WAITING ROW READS ITS TRANSFER BY ITS TAG, which is the
    // transfer's number: the sender's memo and data, for the receiver.
    let login = chain.login(bob, Wrapper::SERVICE)?;
    let rows: serde_json::Value = chain.graphql_auth(
        Wrapper::SERVICE,
        r#"query { mine(user: "bob") { edges { node { kind tag amount transfer { seq memo data by } } } } }"#,
        &login,
    )?;
    assert!(rows.get("errors").is_none(), "{rows}");
    let nodes: Vec<&serde_json::Value> = rows["data"]["mine"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| &edge["node"])
        .collect();
    let waits: Vec<&&serde_json::Value> = nodes
        .iter()
        .filter(|node| node["kind"].as_u64() == Some(kind::WAITING as u64))
        .collect();
    assert_eq!(waits.len(), 1, "{rows}");
    let sent = &waits[0]["transfer"];
    assert_eq!(
        (
            tag_of(&sent["seq"]),
            sent["memo"].as_str(),
            sent["by"].as_str()
        ),
        (tag, Some(MARK), Some("alice")),
        "{rows}"
    );
    assert_eq!(bytes_of(&sent["data"]), data, "{rows}");
    // (A row of another kind names no transfer.)
    assert!(
        nodes
            .iter()
            .filter(|node| node["kind"].as_u64() != Some(kind::WAITING as u64))
            .all(|node| node["transfer"].is_null()),
        "{rows}"
    );

    // Bob accepts, with a memo of his own.
    let escrow = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(kind::WAITING),
        tag: tag.clone(),
    };
    b.transfer(
        token,
        escrow,
        Address::own(bob),
        30.into(),
        Memo::new("received, thanks".into()).unwrap(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    chain.finish_block();

    // THE LINK: the activity of the temporary escrow's address is the two
    // entries of the one waiting transfer, each with its own memo; the
    // sender's data is in the first; and the second NAMES the first
    // (`waited`: the entry whose number is the tag of the address it left).
    let login = chain.login(bob, Wrapper::SERVICE)?;
    let query = format!(
        r#"query {{ history(user: "bob", tokenId: {token}, last: 25) {{ edges {{ node {{ seq transfer {{ time tokenId from to amount flags memo data by waited {{ seq memo by }} }} }} }} }} }}"#
    );
    let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, &query, &login)?;
    assert!(reply.get("errors").is_none(), "{reply}");
    let reply = flat(reply);
    // (Of bob's history of the token, the entries in and out of the
    // temporary escrow: the address whose kind is 1 and whose tag is the
    // transfer's number.)
    let events: Vec<&serde_json::Value> = reply["data"]["history"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| &edge["node"])
        .filter(|node| {
            (node["toKind"].as_u64() == Some(1) && tag_of(&node["toTag"]) == tag)
                || (node["fromKind"].as_u64() == Some(1) && tag_of(&node["fromTag"]) == tag)
        })
        .collect();
    assert_eq!(events.len(), 2, "{reply}");
    let (sent, accepted) = (events[0], events[1]);
    assert_eq!(
        (sent["memo"].as_str(), accepted["memo"].as_str()),
        (Some(MARK), Some("received, thanks"))
    );
    // (The transfer that waits is named by its own number.)
    assert_eq!(tag_of(&sent["seq"]), tag);
    assert!(sent["waited"].is_null(), "{sent}");
    assert_eq!(
        (
            tag_of(&accepted["waited"]["seq"]),
            accepted["waited"]["memo"].as_str(),
            accepted["waited"]["by"].as_str()
        ),
        (tag, Some(MARK), Some("alice")),
        "{accepted}"
    );
    assert_eq!(bytes_of(&sent["data"]), data, "{sent}");
    assert_eq!(
        (
            sent["a"].as_str(),
            sent["b"].as_str(),
            sent["fromKind"].as_u64()
        ),
        (Some("alice"), Some("alice"), Some(0))
    );
    assert_eq!(
        (
            sent["c"].as_str(),
            sent["d"].as_str(),
            sent["toKind"].as_u64(),
            tag_of(&sent["toTag"])
        ),
        (Some("alice"), Some("bob"), Some(1), tag)
    );
    assert_eq!(
        (
            accepted["a"].as_str(),
            accepted["b"].as_str(),
            accepted["fromKind"].as_u64(),
            tag_of(&accepted["fromTag"])
        ),
        (Some("alice"), Some("bob"), Some(1), tag)
    );
    assert_eq!(
        (
            accepted["c"].as_str(),
            accepted["d"].as_str(),
            accepted["toKind"].as_u64()
        ),
        (Some("bob"), Some("bob"), Some(0))
    );
    assert_eq!(sent["flags"].as_u64(), Some(flag::PROVE as u64));
    // A mint and a burn are entries like any other: out of unissued,
    // into retired.
    let login = chain.login(alice, Wrapper::SERVICE)?;
    let reply: serde_json::Value = chain.graphql_auth(
        Wrapper::SERVICE,
        &format!(
            r#"query {{ history(user: "alice", last: 50) {{ edges {{ node {{ {MOVES} }} }} }} }}"#
        ),
        &login,
    )?;
    let reply = flat(reply);
    let kinds: Vec<(u64, u64)> = reply["data"]["history"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            (
                edge["node"]["fromKind"].as_u64().unwrap(),
                edge["node"]["toKind"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(kinds.first(), Some(&(kind::UNISSUED as u64, 0)), "{reply}");
    assert!(kinds.contains(&(0, kind::RETIRED as u64)), "{reply}");
    Ok(())
}

/// WHAT A TRANSFER STORES, AND IS BILLED: its address rows as before, and
/// its entry in the history log, which is in the main state and paid by
/// the transaction that makes the transfer: 5 rows of 211 bytes, billed
/// 316, for a plain transfer between two own balances.
#[psibase::test_case(packages("Tokens"))]
fn the_disk_a_transfer_uses_is_what_it_was(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    let keeper = account!("keeper");
    for account in [alice, bob, keeper] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a.create(Precision::new(0).unwrap(), 1_000.into()).get()?;
    all_accept(&chain, token);
    a.mint(token, 500.into(), "".into()).get()?;
    let k = Wrapper::push_from(&chain, keeper);
    k.setOffer(token, Kind(kind::FIRST_FREE), Some(Terms(FUEL_TERMS)))
        .get()?;
    let memo = |text: &str| Memo::new(text.into()).unwrap();
    let held_for = |account| Address {
        trustee: keeper,
        beneficiary: account,
        kind: Kind(kind::FIRST_FREE),
        tag: Tag::NONE,
    };
    // Only a service that bills is told what a transaction stored.
    a_stand_in_bills(&chain);
    // What each transaction stored, net, in billed bytes, as it was
    // settled (gofractally/psibase#2437; a row is billed by the node's
    // curve over its key and value, gofractally/psibase#2509; and there
    // is no breakdown by write, the node counts and calls nobody).
    let mut used: Vec<(String, i64)> = Vec::new();
    let mut note = |what: &str, result: ChainResult<Seq>| -> Result<(), psibase::Error> {
        result.get()?;
        println!("{what}:\n{}", chain.trace_disk_usage(&result.trace));
        let stored = result.trace.storage_settled().expect("settled").user;
        used.push((
            what.to_string(),
            stored.objectiveAdded as i64 - stored.objectiveRemoved as i64,
        ));
        Ok(())
    };

    note(
        "waits",
        a.transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            10.into(),
            memo("rent"),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ),
    )?;
    let waiting = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(kind::WAITING),
        tag: Tag(waiting_tag(&chain, 10)),
    };
    note(
        "accepted",
        Wrapper::push_from(&chain, bob).transfer(
            token,
            waiting,
            Address::own(bob),
            10.into(),
            memo(""),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ),
    )?;
    note(
        "deposited",
        a.transfer(
            token,
            Address::own(alice),
            held_for(alice),
            100.into(),
            memo("fuel"),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ),
    )?;
    note(
        "settled",
        k.transfer(
            token,
            held_for(alice),
            Address::own(keeper),
            30.into(),
            memo(""),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ),
    )?;
    note(
        "row to row",
        k.transfer(
            token,
            held_for(alice),
            held_for(bob),
            20.into(),
            memo("moved"),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ),
    )?;
    note(
        "emptied",
        k.transfer(
            token,
            held_for(alice),
            Address::own(keeper),
            50.into(),
            memo(""),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ),
    )?;
    // A PLAIN TRANSFER, between two own balances that both exist, with no
    // memo and no data: no address row is made or removed, so all it
    // stores is its LOG ENTRY. Counted here row by row, in the service's
    // own rows of the main state and of the write-only database.
    Wrapper::push_from(&chain, bob)
        .setState(token, State::Accept as u8)
        .get()?;
    let own = psio::to_key(&Wrapper::SERVICE);
    let rows_of = |db: DbId| -> BTreeMap<Vec<u8>, usize> {
        chain
            .database_rows(db)
            .into_iter()
            .filter(|(key, _)| key.starts_with(&own))
            .collect()
    };
    let (main_before, display_before) = (rows_of(DbId::Service), rows_of(DbId::WriteOnly));
    note(
        "plain",
        a.transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            7.into(),
            memo(""),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ),
    )?;
    let (main_after, display_after) = (rows_of(DbId::Service), rows_of(DbId::WriteOnly));
    let new: Vec<(usize, usize)> = main_after
        .iter()
        .filter(|(key, _)| !main_before.contains_key(*key))
        .map(|(key, value)| (key.len(), *value))
        .collect();
    let (rows, bytes) = (
        new.len(),
        new.iter().map(|(key, value)| key + value).sum::<usize>(),
    );
    let billed: u64 = new
        .iter()
        .map(|(key, value)| psibase::storage_cost(*key as u64, *value as u64))
        .sum();
    println!(
        "MEASURE transfer what=\"plain, two own balances, no memo, no data\" rows={rows} bytes={bytes} billed={billed} keys_values={new:?}"
    );
    // THE LOG ROW (key 19, the packed transfer 76) AND ITS FOUR INDEX
    // ENTRIES (each party's: key 27 and key 31, no value): 5 rows, 211
    // bytes, billed 142 + 2 x 41 + 2 x 46 = 316.
    let mut shape = new.clone();
    shape.sort_unstable();
    assert_eq!(shape, [(19, 76), (27, 0), (27, 0), (31, 0), (31, 0)]);
    assert_eq!((rows, bytes, billed), (5, 211, 316));
    // No row of the main state went, none changed its size, and the
    // write-only database is as it was.
    assert_eq!(main_after.len(), main_before.len() + 5);
    assert!(main_before
        .iter()
        .all(|(key, value)| main_after.get(key) == Some(value)));
    assert_eq!(display_after, display_before);

    // An address row is 80 bytes with its key, whatever the address: a
    // stored key of 40 (the table's prefix, 10; the index, 1; beneficiary,
    // token, trustee, kind and tag, 29) and a value of 40. That is
    // 80 + 12 + 80 * 80 / 256 = 117 billed bytes. A row written again at
    // the same length is no change. (The display index's entry, 70
    // bytes, is in the write-only database: recorded at settlement, not
    // part of the objective net, not charged.)
    let row = psibase::storage_cost(40, 40) as i64;
    assert_eq!(row, 117);
    // EVERY TRANSFER ALSO STORES ITS LOG ENTRY, billed to the transaction
    // that makes it: the log row (a key of 19 and the packed transfer, 76
    // bytes and its memo) and, for each distinct account of its two
    // addresses, two index entries (keys of 27 and 31, no value).
    let entry = |memo: u64, parties: u64| {
        (psibase::storage_cost(19, 76 + memo)
            + parties * (psibase::storage_cost(27, 0) + psibase::storage_cost(31, 0)))
            as i64
    };
    assert_eq!(entry(0, 2), 316);
    let was = [
        // The temporary escrow's row. The receiver's row is not written.
        ("waits", row + entry(4, 2)),
        // The escrow's row goes; the receiver's balance row is there
        // already (it accepted the token: that is when it was made).
        ("accepted", -row + entry(0, 2)),
        // Opened under the keeper's offer: the row.
        ("deposited", row + entry(4, 2)),
        // (The keeper's own balance row was made when it accepted.)
        ("settled", entry(0, 2)),
        // (Three accounts: the keeper and the two it holds for.)
        ("row to row", row + entry(5, 3)),
        // Kept at zero: the row stays; the keeper's balance exists.
        ("emptied", entry(0, 2)),
        // What the transaction is billed for a plain transfer.
        ("plain", 316),
    ];
    assert_eq!(used, was.map(|(what, stored)| (what.to_string(), stored)));
    Ok(())
}

/// THE ADDRESS ROW'S LAYOUT, AS OTHER CODE DECLARES IT, IS THIS SERVICE'S.
/// The billing service reads a payer's prepaid row itself, by its key,
/// through a copy of the row and of its key in the shared declarations
/// (`psibase::services::tokens`: `AddressRow`, `ADDRESS_TABLE`,
/// `address_key`). If that copy and this service's table came apart,
/// every payer would read as having nothing and every transaction be
/// refused, the one that fixed it among them. So: the table's number is
/// the declared one; the declared key finds the row this service wrote;
/// the bytes stored are the bytes of the declared row; and what the
/// declared row says is what `getEscrow` says.
#[psibase::test_case(packages("Tokens"))]
fn the_declared_layout_of_an_address_row_is_this_services(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::tokens as declared;
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .create(Precision::new(2).unwrap(), 1_000_000.into())
        .get()?;
    a.mint(token, 5_000.into(), "".into()).get()?;
    // A balance, an escrow with a kind, and one with a tag and an order.
    let tag = Tag(0xab00_0000_0000_00cd);
    let kept = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(31),
        tag: Tag::NONE,
    };
    let tagged = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(40),
        tag,
    };
    a.setOffer(
        token,
        Kind(31),
        Some(Terms(
            terms::TRUSTEE_WITHDRAWS | terms::ANYONE_DEPOSITS | terms::KEEP_ZERO,
        )),
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        kept.clone(),
        70.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        tagged.clone(),
        9.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.setOrder(token, tagged.clone(), true, None).get()?;

    assert_eq!(
        declared::ADDRESS_TABLE,
        <AddressTable as Table<AddressRow>>::TABLE_INDEX
    );
    assert_eq!(declared::SERVICE, Wrapper::SERVICE);
    let stored: Vec<AddressRow> = chain
        .open::<_, AddressTable>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(stored.len(), 3);
    for address in [Address::own(alice), kept, tagged] {
        let as_declared = declared::Address {
            trustee: address.trustee,
            beneficiary: address.beneficiary,
            kind: address.kind,
            tag: address.tag,
        };
        // THE TWO TYPES ARE ONE: the same 25 bytes, which either reads.
        let packed = psio::to_pssz(&address);
        assert_eq!(packed.len(), 25, "{address:?}");
        assert_eq!(packed, psio::to_pssz(&as_declared), "{address:?}");
        assert_eq!(
            psio::from_pssz::<declared::Address>(&packed).unwrap(),
            as_declared
        );
        assert_eq!(psio::from_pssz::<Address>(&packed).unwrap(), address);
        let mut key = psio::to_key(&(declared::SERVICE, declared::ADDRESS_TABLE));
        key.extend_from_slice(&declared::address_key(token, &as_declared));
        let bytes = chain
            .kv_get_bytes(DbId::Service, &key)
            .unwrap_or_else(|| panic!("the declared key finds no row for {address:?}"));
        let row: declared::AddressRow =
            psio::from_pssz(&bytes).expect("the stored bytes are a declared row");
        let own = stored
            .iter()
            .find(|r| {
                (r.trustee, r.beneficiary, r.kind, r.tag)
                    == (
                        address.trustee,
                        address.beneficiary,
                        address.kind.0,
                        address.tag.0,
                    )
            })
            .unwrap();
        assert_eq!(bytes, psio::to_pssz(own), "{address:?}");
        assert_eq!(
            (
                row.beneficiary,
                row.trustee,
                row.kind,
                row.token,
                row.tag,
                row.amount,
                row.terms,
                row.orders
            ),
            (
                own.beneficiary,
                own.trustee,
                own.kind,
                own.token,
                own.tag,
                own.amount,
                own.terms,
                own.orders
            )
        );
        assert_eq!(psio::to_pssz(&row), bytes);
        assert_eq!(
            row.amount,
            a.getEscrow(token, address.clone()).get()?.amount.value,
            "{address:?}"
        );
    }
    // The stored row with its key: a key of 40 bytes (the service and
    // the table, 10; the index, 1; beneficiary 8, token 4, trustee 8,
    // kind 1, tag 8) and a value of 40 (the row's 39 bytes behind the
    // one byte a record that may grow has before it).
    let own_key = {
        let mut key = psio::to_key(&(declared::SERVICE, declared::ADDRESS_TABLE));
        key.extend_from_slice(&declared::address_key(
            token,
            &declared::Address::own(alice),
        ));
        key
    };
    assert_eq!(own_key.len(), 40);
    assert_eq!(
        chain.kv_get_bytes(DbId::Service, &own_key).unwrap().len(),
        40
    );
    Ok(())
}

/// THE BYTES OF AN ADDRESS, fixed for good: trustee, beneficiary, kind,
/// tag, 25 bytes with nothing before or between them. This service's
/// type and the one every caller has (`psibase::services::tokens`) pack
/// to the same bytes: the vector here is the one of that module's own
/// test (`address_tests::VECTOR`). (The wallet's client API is no third
/// twin: its `Address` is what a view is shown, with its accounts as
/// text and the tag's name beside it, and never these bytes.)
#[test]
fn an_address_packs_to_its_25_bytes_and_the_final_records_to_theirs() {
    use psibase::services::tokens as declared;
    const VECTOR: [u8; 25] = [
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, // trustee
        0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, // beneficiary
        0x21, // kind
        0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0xf8, // tag
    ];
    let address = Address {
        trustee: AccountNumber::new(0x0807060504030201),
        beneficiary: AccountNumber::new(0x1817161514131211),
        kind: Kind(0x21),
        tag: Tag(0xf837363534333231),
    };
    assert_eq!(psio::to_pssz(&address), VECTOR);
    assert_eq!(psio::from_pssz::<Address>(&VECTOR).unwrap(), address);
    assert_eq!(psio::to_pssz(&declared::Address::from(address)), VECTOR);
    // The rules' form and back lose nothing.
    assert_eq!(Address::of(&address.addr()), address);
    assert_eq!(Address::own(account!("alice")).tag, Tag::NONE);
    // The other small records that never change: an offer's key, 9
    // bytes; a token's whole name, 16.
    let key = crate::OfferKey {
        trustee: account!("alice"),
        kind: Kind(17),
    };
    assert_eq!(psio::to_pssz(&key).len(), 9);
    assert_eq!(
        psio::to_pssz(&key),
        psio::to_pssz(&declared::OfferKey {
            trustee: key.trustee,
            kind: key.kind
        })
    );
    let name = crate::IssuerName {
        issuer: account!("alice"),
        name: psibase::services::token_types::TokenName::from_exact("usd").unwrap(),
    };
    assert_eq!(psio::to_pssz(&name).len(), 16);
    assert_eq!(
        psio::to_pssz(&name),
        psio::to_pssz(&declared::IssuerName {
            issuer: name.issuer,
            name: name.name
        })
    );
}

/// THE ISSUER'S NAME OF A TOKEN, on a chain: one 64-bit number, given
/// once by the issuer, unique for the issuer, read by other services
/// (`getName`, `getNamed`) and by pages (the query's `name`, `label` and
/// `tokenByName`). One issuer holds psi of two networks as
/// `bridge.open-psi` and `bridge.closed-psi`; a token named as its
/// issuer's account is called by that name alone.
#[psibase::test_case(packages("Tokens"))]
fn an_issuer_names_its_token_and_a_page_reads_what_it_is_called(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::token_types::{label, TokenName};
    let bridge = account!("bridge");
    let alice = account!("alice");
    for account in [bridge, alice] {
        chain.new_account(account)?;
    }
    let b = Wrapper::push_from(&chain, bridge);
    let a = Wrapper::push_from(&chain, alice);
    let create = |who: AccountNumber| {
        Wrapper::push_from(&chain, who)
            .create(Precision::new(4).unwrap(), 1_000_000.into())
            .get()
    };
    let (from_open, from_closed, unnamed) = (create(bridge)?, create(bridge)?, create(bridge)?);
    let (alices, own, stray) = (create(alice)?, create(alice)?, create(alice)?);
    let name = |text: &str| TokenName::from_exact(text).unwrap();
    let set = |who: AccountNumber, token: u32, name: TokenName| {
        Wrapper::push_from(&chain, who).setName(token, name)
    };

    // No text that is not a name has a code: capitals, a digit first, two
    // hyphens together, a dot, 19 characters.
    for text in [
        "",
        "PSI",
        "1a",
        "open--psi",
        "open.psi",
        "abcdefghijklmnopqrs",
    ] {
        assert_eq!(TokenName::from_exact(text), None, "{text:?}");
    }
    // 0 is no name.
    refused(
        set(bridge, from_open, TokenName::new(0)),
        "not a token name",
    );
    // Only the issuer.
    refused(set(alice, from_open, name("open-psi")), "owner");
    assert_eq!(b.getName(from_open).get()?, None);

    set(bridge, from_open, name("open-psi")).get()?;
    // Once: never changed, never given again.
    refused(set(bridge, from_open, name("open-psi")), "named already");
    refused(set(bridge, from_open, name("gold")), "named already");
    // Another name for another token; not the same name twice.
    refused(
        set(bridge, from_closed, name("open-psi")),
        "the issuer has used this name before",
    );
    set(bridge, from_closed, name("closed-psi")).get()?;
    // Another issuer's names are its own.
    set(alice, alices, name("open-psi")).get()?;
    // Named as its issuer's account.
    set(alice, own, name("alice")).get()?;
    // Created with its name: all of it or none.
    let born = |who: AccountNumber, name: TokenName| {
        Wrapper::push_from(&chain, who).createNamed(
            Precision::new(2).unwrap(),
            500.into(),
            TokenSettings::NONE,
            Proxies::NONE,
            name,
        )
    };
    assert!(born(alice, name("open-psi"))
        .trace
        .error_text()
        .is_some_and(|e| e.contains("the issuer has used this name before")));
    assert!(born(alice, TokenName::new(0))
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not a token name")));
    let gold = born(alice, name("usd-savings")).get()?;
    assert_eq!(gold, stray + 1, "a refused creation makes no token");
    assert_eq!(a.getNamed(alice, name("usd-savings")).get()?, Some(gold));

    // A NUMBER THAT IS NO NAME'S CODE IS REFUSED ON CHAIN, by `setName`
    // and by `createNamed` (which then makes no token): nothing is stored
    // for it, and the token can still be named.
    let odd = (1..10_000u64)
        .map(|n| name("gold").value ^ (n << 40))
        .map(TokenName::new)
        .find(|n| n.text().is_none())
        .expect("some number near a name's is no name's");
    refused(set(alice, stray, odd), "not a token name");
    assert!(born(alice, odd)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not a token name")));
    assert_eq!(a.getName(stray).get()?, None);
    assert_eq!(a.getNamed(alice, odd).get()?, None);
    assert_eq!(
        born(alice, name("after-odd")).get()?,
        gold + 1,
        "a refused name makes no token"
    );

    let named = |issuer: AccountNumber, text: &str| crate::IssuerName {
        issuer,
        name: name(text),
    };
    assert_eq!(a.getName(from_open).get()?, Some(named(bridge, "open-psi")));
    assert_eq!(
        a.getName(from_closed).get()?,
        Some(named(bridge, "closed-psi"))
    );
    assert_eq!(a.getName(alices).get()?, Some(named(alice, "open-psi")));
    assert_eq!(a.getName(unnamed).get()?, None);
    assert_eq!(a.getNamed(bridge, name("open-psi")).get()?, Some(from_open));
    assert_eq!(
        a.getNamed(bridge, name("closed-psi")).get()?,
        Some(from_closed)
    );
    assert_eq!(a.getNamed(alice, name("open-psi")).get()?, Some(alices));
    assert_eq!(a.getNamed(bridge, name("psi")).get()?, None);
    assert_eq!(a.getNamed(bridge, TokenName::new(0)).get()?, None);
    chain.finish_block();

    // A NAME ROW HAS A FIXED SIZE: the token, the issuer and the name's
    // number (and the one byte every row's value begins with), and its
    // second key the issuer and the number (the name was two texts: a
    // row and a key of any length).
    let rows = chain.open::<_, NameTable>();
    let stored: Vec<_> = rows.get_index_pk().iter().collect();
    assert_eq!(stored.len(), 6);
    for row in &stored {
        assert_eq!(psio::to_pssz(row).len(), 1 + 4 + 8 + 8, "{row:?}");
    }

    // What a page reads, signed in or not.
    let login = chain.login(alice, Wrapper::SERVICE)?;
    let ask = |query: &str| -> serde_json::Value {
        chain
            .graphql_auth(Wrapper::SERVICE, &format!("query {{ {query} }}"), &login)
            .unwrap()
    };
    let ids = [from_open, from_closed, unnamed, alices, own, stray, gold];
    let reply = ask(&format!("tokens(ids: {ids:?}) {{ id issuer name label }}"));
    let shown: Vec<(Option<String>, String)> = reply["data"]["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["name"].as_str().map(str::to_string),
                t["label"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let line = |name: Option<&str>, label: &str| (name.map(str::to_string), label.to_string());
    assert_eq!(
        shown,
        vec![
            line(Some("open-psi"), "bridge.open-psi"),
            line(Some("closed-psi"), "bridge.closed-psi"),
            line(None, &format!("bridge.#{unnamed}")),
            line(Some("open-psi"), "alice.open-psi"),
            // Named as its issuer's account: the name alone.
            line(Some("alice"), "alice"),
            // Refused a number that is no name's code: still unnamed.
            line(None, &format!("alice.#{stray}")),
            line(Some("usd-savings"), "alice.usd-savings"),
        ]
    );
    // THE RULE IS ONE RULE: what the query says is what the shared
    // declaration says (`psibase::services::token_types::label`, which
    // every other service uses) and what this package's own says.
    for (id, (_, shown)) in ids.iter().zip(&shown) {
        let row = a.getToken(*id).get()?.unwrap();
        let name = a.getName(*id).get()?.map(|n| n.name);
        assert_eq!(&label(row.issuer, name, *id), shown);
        let own_rule = tokens_core::name::label(
            &row.issuer.to_string(),
            name.and_then(|n| tokens_core::name::TokenName::from_number(n.value))
                .as_ref(),
            *id,
        );
        assert_eq!(&own_rule, shown);
    }
    let by_name = |issuer: &str, name: &str| {
        ask(&format!(
            r#"tokenByName(issuer: "{issuer}", name: "{name}") {{ id label }}"#
        ))
    };
    let found = |issuer: &str, name: &str| by_name(issuer, name)["data"]["tokenByName"].clone();
    assert_eq!(found("bridge", "closed-psi")["id"], from_closed);
    assert_eq!(found("bridge", "closed-psi")["label"], "bridge.closed-psi");
    assert_eq!(found("alice", "open-psi")["id"], alices);
    assert_eq!(found("alice", "alice")["label"], "alice");
    assert!(found("bridge", "psi").is_null());
    // Text that is no name is not a `TokenName`: the query is refused.
    assert!(by_name("bridge", "Not A Name").get("errors").is_some());

    // A NAME, ONCE GIVEN, IS NEVER GIVEN AGAIN: also after the token that
    // had it is cancelled and its record swept. The token is gone for
    // every reader, by its number and by its name; the name stays used.
    b.cancel(from_closed, 0).get()?;
    b.sweep(
        from_closed,
        vec![Address::own(bridge)],
        vec![],
        vec![],
        true,
    )
    .get()?;
    assert!(a.getToken(from_closed).get()?.is_none());
    assert_eq!(a.getName(from_closed).get()?, None);
    assert_eq!(a.getNamed(bridge, name("closed-psi")).get()?, None);
    chain.finish_block();
    assert!(found("bridge", "closed-psi").is_null());
    refused(
        set(bridge, unnamed, name("closed-psi")),
        "the issuer has used this name before",
    );
    assert!(born(bridge, name("closed-psi"))
        .trace
        .error_text()
        .is_some_and(|e| e.contains("the issuer has used this name before")));
    assert_eq!(b.getName(unnamed).get()?, None);
    // Another issuer's use of the same name is its own.
    born(alice, name("closed-psi")).get()?;
    // WHAT STAYS STORED OF A SWEPT TOKEN is its name's row and that row's
    // second-key entry, as the node keeps them: a key of 15 bytes (the
    // service and the table, 10; the index, 1; the token, 4) with the
    // row's 21 bytes, and a key of 27 (the same 11; the issuer, 8; the
    // name, 8) with the row's own key after the service and the table
    // (the index and the token, 5 bytes) as its value: 68 bytes in all.
    let prefix = psio::to_key(&(Wrapper::SERVICE, 10u16));
    let key = |index: u8, rest: Vec<u8>| {
        let mut key = prefix.clone();
        key.extend_from_slice(&psio::to_key(&index));
        key.extend_from_slice(&rest);
        key
    };
    let row_key = key(0, psio::to_key(&from_closed));
    let name_key = key(1, psio::to_key(&(bridge, name("closed-psi"))));
    let row = chain.kv_get_bytes(DbId::Service, &row_key).unwrap();
    let entry = chain.kv_get_bytes(DbId::Service, &name_key).unwrap();
    assert_eq!(
        (row_key.len(), row.len(), name_key.len(), entry.len()),
        (15, 21, 27, 5)
    );
    assert_eq!(entry, row_key[10..]);
    Ok(())
}

/// A TOKEN'S PUBLIC TOTALS ON A CHAIN (gofractally/psibase#2470): kept in
/// the token's record with each movement and read by anybody's page (the
/// query's `tokenStats`), with no sign-in.
#[psibase::test_case(packages("Tokens"))]
fn a_tokens_totals_are_public_and_count_what_changes_hands_and_what_changes_keeper(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    let exchange = account!("exchange");
    for account in [alice, bob, exchange] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let token = a
        .create(Precision::new(2).unwrap(), 1_000_000.into())
        .get()?;
    // (The record itself: the totals are its own members.)
    let stats = || {
        chain
            .open::<_, TokenTable>()
            .get_index_pk()
            .get(&token)
            .unwrap()
    };
    assert_eq!(
        (stats().transfers, stats().holders),
        (0, 0),
        "a token nobody holds yet"
    );
    // Issued into the issuer's own balance: the issuer's, kept by the
    // issuer: in no total. The issuer holds some now.
    a.mint(token, 10_000.into(), "".into()).get()?;
    assert_eq!(
        (stats().transfers, stats().moves, stats().holders),
        (0, 0, 1)
    );
    for account in [bob, exchange] {
        Wrapper::push_from(&chain, account).accept(token).get()?;
        Wrapper::push_from(&chain, account)
            .setState(token, 1)
            .get()?;
    }
    // A transfer: another account's now.
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        2_500.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    // Into the exchange's keeping, still bob's: a custody move.
    Wrapper::push_from(&chain, exchange)
        .setOffer(token, Kind(16), Some(Terms(0x07)))
        .get()?;
    let kept = Address {
        trustee: exchange,
        beneficiary: bob,
        kind: Kind(16),
        tag: Tag::NONE,
    };
    b.transfer(
        token,
        Address::own(bob),
        kept.clone(),
        400.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    // Bob retires 100: a transfer, to the issuer's retired address.
    b.burn(token, 100.into(), "".into()).get()?;
    let s = stats();
    assert_eq!(
        (s.transfers, s.volume, s.moves, s.moved, s.holders),
        (2, 2_600, 1, 400, 2)
    );
    // (The day of the block: a test chain's clock starts in 1970.)
    chain.finish_block();

    // A page, signed in or not.
    let reply: serde_json::Value = chain.graphql(
        Wrapper::SERVICE,
        &format!("query {{ tokenStats(tokenId: {token}) {{ transfers volume custodyMoves custodyVolume holders issued retired day }} none: tokenStats(tokenId: 999) {{ transfers }} tokenDays(tokenId: {token}) {{ day }} }}"),
    )?;
    let t = &reply["data"]["tokenStats"];
    assert_eq!(
        (
            // Counts are numbers; a volume and an amount their digits.
            t["transfers"].as_u64(),
            digits(&t["volume"]),
            t["custodyMoves"].as_u64(),
            digits(&t["custodyVolume"]),
            t["holders"].as_u64(),
            digits(&t["issued"]),
            digits(&t["retired"])
        ),
        (
            Some(2),
            "2600".to_string(),
            Some(1),
            "400".to_string(),
            Some(2),
            "10000".to_string(),
            "100".to_string()
        ),
        "{reply}"
    );
    assert_eq!(t["day"].as_u64(), Some(u64::from(s.day)));
    assert!(reply["data"]["none"].is_null());
    // No day of it is closed yet: the series is empty, and is answered.
    assert_eq!(
        reply["data"]["tokenDays"].as_array().map(Vec::len),
        Some(0),
        "{reply}"
    );

    // TWO DAYS LATER the token moves again: the totals as they stood at
    // the close of its last active day are one stored event, which the
    // query gives; the day before it stays the only point.
    chain.start_block_after(MicroSeconds::from_ticks(2 * 86_400_000_000));
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        1.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        1.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    chain.finish_block();
    chain.finish_block();
    let now = stats();
    assert_eq!(
        (now.transfers, now.volume, u32::from(now.day)),
        (4, 2_602, u32::from(s.day) + 2)
    );
    let reply: serde_json::Value = chain.graphql(
        Wrapper::SERVICE,
        &format!("query {{ tokenDays(tokenId: {token}) {{ day transfers volume custodyMoves custodyVolume holders issued retired }} }}"),
    )?;
    let days = reply["data"]["tokenDays"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(days.len(), 1, "{reply}");
    let d = &days[0];
    assert_eq!(
        (
            d["day"].as_u64(),
            d["transfers"].as_u64(),
            digits(&d["volume"]),
            d["custodyMoves"].as_u64(),
            digits(&d["custodyVolume"]),
            d["holders"].as_u64(),
            digits(&d["issued"]),
            digits(&d["retired"])
        ),
        (
            Some(u64::from(s.day)),
            Some(2),
            "2600".to_string(),
            Some(1),
            "400".to_string(),
            Some(2),
            "10000".to_string(),
            "100".to_string()
        ),
        "{reply}"
    );
    Ok(())
}

/// Stores a file of one chunk in the content store (the Files app,
/// `ipfs`) as `who`, where every node has it: its handle.
pub(crate) fn store_file(
    chain: &Chain,
    who: AccountNumber,
    bytes: &[u8],
) -> psibase::files_format::Cid {
    use psibase::services::ipfs;
    ipfs::Wrapper::push_from(chain, who)
        .putChunks(
            vec![ipfs::ChunkIn {
                hash: psibase::files_format::sha256(bytes).into(),
                data: bytes.to_vec(),
            }],
            0,
        )
        .get()
        .unwrap();
    psibase::files_format::Cid::of_chunk(bytes)
}

/// A TOKEN'S ICON IS A HANDLE INTO THE CONTENT STORE, in binary: the 36
/// bytes of a content id, in a row of its own; the issuer sets it,
/// replaces it and takes it away, with an event where it changed; bytes
/// that are no content id are refused; THE FILE IS IN THE STORE AND AT
/// MOST 32 KiB WHEN IT IS SET (the store is asked, in the transaction);
/// and a query answers it as the content id's text (as text) and as its
/// 36 bytes (as pql).
#[psibase::test_case(packages("Tokens"))]
fn a_tokens_icon_is_a_handle_the_issuer_sets_replaces_and_removes(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::files_format::Cid;
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let token = a
        .create(Precision::new(2).unwrap(), 1_000_000.into())
        .get()?;
    let icons = || -> Vec<(u32, PackageHandle)> {
        chain
            .open::<_, IconTable>()
            .get_index_pk()
            .iter()
            .map(|r| (r.token, r.handle))
            .collect()
    };
    // The UI events of this service since the last call.
    let events = || -> Vec<(Audience, Event)> {
        chain.finish_block();
        chain
            .take_events()
            .into_iter()
            .filter(|e| e.service == Wrapper::SERVICE && e.kind == events::Kind::Ui as u32)
            .map(|e| {
                let (audience, body) = events::unpack(&e.event).expect("a packed event");
                let (_, event) = events::unpack_body(body).expect("one of this service's events");
                (audience, event)
            })
            .collect()
    };
    events();

    // THE FORM RULE IS THE CONTENT STORE'S: the service's check
    // (`tokens_core::is_content_id`) says what `Cid::from_bytes` says, for
    // every value of each of the four leading bytes.
    let png = store_file(&chain, bob, b"a png, say");
    for place in 0..4 {
        for value in 0..=255u8 {
            let mut bytes = png.to_bytes();
            bytes[place] = value;
            assert_eq!(
                tokens_core::is_content_id(&bytes),
                Cid::from_bytes(&bytes).is_some(),
                "byte {place} = {value:#x}"
            );
        }
    }

    // Refused: bytes that are no content id (a wrong version; a codec
    // that is no file's; a sha-256 alone, padded; all zeros), by the
    // issuer; and anything from somebody else.
    for (place, value) in [(0usize, 0u8), (1, 0x71), (2, 0x13), (3, 0x1f)] {
        let mut bytes = png.to_bytes();
        bytes[place] = value;
        refused(a.setIcon(token, bytes), "not a content id");
    }
    let mut padded = [0u8; 36];
    padded[..32].copy_from_slice(&png.digest);
    refused(a.setIcon(token, padded), "not a content id");
    refused(a.setIcon(token, [0; 36]), "not a content id");
    refused(b.setIcon(token, png.to_bytes()), "owner");
    refused(b.removeIcon(token), "owner");
    refused(a.removeIcon(token), "token has no icon");
    refused(a.setIcon(999, png.to_bytes()), "token not found");
    // THE STORE IS ASKED FOR THE FILE'S SIZE. Refused: a handle nothing
    // is stored under (the same bytes' hash as a file of several chunks;
    // a file nobody stored); a stored file of one byte more than an icon
    // may be. Taken: one of exactly that many (below), whoever stored it.
    refused(
        a.setIcon(token, Cid::node(png.digest).to_bytes()),
        "the icon's file is not in the file store: store it first",
    );
    refused(
        a.setIcon(token, Cid::of_chunk(b"stored by nobody").to_bytes()),
        "the icon's file is not in the file store: store it first",
    );
    let most = tokens_core::MAX_ICON_BYTES as usize;
    let over = store_file(&chain, alice, &vec![7u8; most + 1]);
    refused(
        a.setIcon(token, over.to_bytes()),
        "an icon's file is at most 32,768 bytes",
    );
    assert!(icons().is_empty());
    assert!(events().is_empty());

    // Set: the row is the handle, and nothing else; the event says it,
    // to everybody.
    a.setIcon(token, png.to_bytes()).get()?;
    assert_eq!(icons(), [(token, png.to_bytes())]);
    assert_eq!(
        events(),
        [(
            Audience::Public,
            Event::IconSet {
                token,
                handle: png.to_bytes()
            }
        )]
    );
    // The row's value: the size of its fixed part (40: both members are
    // of fixed size), the token's number and the 36 bytes.
    let row = chain
        .open::<_, IconTable>()
        .get_index_pk()
        .get(&token)
        .unwrap();
    let mut stored = vec![40u8];
    stored.extend_from_slice(&token.to_le_bytes());
    stored.extend_from_slice(&png.to_bytes());
    assert_eq!(psio::to_pssz(&row), stored);

    // The same handle again: nothing is written and nothing is said.
    a.setIcon(token, png.to_bytes()).get()?;
    assert!(events().is_empty());

    // The token's record, which every transfer reads, has no part in it.
    let record = psio::to_pssz(
        &chain
            .open::<_, TokenTable>()
            .get_index_pk()
            .get(&token)
            .unwrap(),
    );

    // A query answers the handle as the scalar `ContentId`: its 36 bytes
    // on the wire (pql), and the content id's text for a reader that
    // writes the answer as text (a client's host, given the scalar's
    // text form; psio's client here).
    let pql = |query: &str| pql_answer(&chain, alice, query);
    let query = format!("{{ token(tokenId: {token}) {{ id icon }} }}");
    let (answer, wire) = pql(&query);
    assert_eq!(
        answer["data"]["token"],
        serde_json::json!({ "id": token, "icon": png.to_string() }),
        "{answer}"
    );
    let text = |query: &str| pql(query).0;
    // On the wire the handle is its 36 bytes, and its text is not there.
    let bytes = png.to_bytes();
    assert!(
        wire.windows(36).any(|window| window == bytes),
        "the pql answer does not hold the handle's bytes"
    );
    let cid_text = png.to_string();
    assert!(!wire
        .windows(cid_text.len())
        .any(|window| window == cid_text.as_bytes()));

    // Another in its place: the largest file an icon may be.
    let large = store_file(&chain, alice, &vec![7u8; most]);
    a.setIcon(token, large.to_bytes()).get()?;
    assert_eq!(icons(), [(token, large.to_bytes())]);
    assert_eq!(
        events(),
        [(
            Audience::Public,
            Event::IconSet {
                token,
                handle: large.to_bytes()
            }
        )]
    );
    assert_eq!(
        text(&query)["data"]["token"]["icon"],
        serde_json::json!(large.to_string())
    );

    // Taken away: no row, the event, and the query answers null.
    a.removeIcon(token).get()?;
    assert!(icons().is_empty());
    assert_eq!(events(), [(Audience::Public, Event::IconRemoved { token })]);
    assert_eq!(
        text(&query)["data"]["token"]["icon"],
        serde_json::Value::Null
    );
    refused(a.removeIcon(token), "token has no icon");

    assert_eq!(
        psio::to_pssz(
            &chain
                .open::<_, TokenTable>()
                .get_index_pk()
                .get(&token)
                .unwrap()
        ),
        record,
        "setting and removing an icon wrote the token's record"
    );
    Ok(())
}

/// THE ISSUER'S THREE VERBS OVER ITS RECORD FOR AN ACCOUNT: `allowHolder`
/// records "approved", `denyHolder` "rejected", `forgetHolder` takes the
/// record away; each tells the account and the issuer where the record
/// changed, and only then.
#[psibase::test_case(packages("Tokens"))]
fn the_issuer_allows_denies_and_forgets_a_holder(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::tokens::{HOLDER_APPROVED, HOLDER_NONE, HOLDER_REJECTED};
    let (alice, bob, dave) = (account!("alice"), account!("bob"), account!("dave"));
    for account in [alice, bob, dave] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let d = Wrapper::push_from(&chain, dave);
    let two = Precision::new(2).unwrap();
    let chosen = a
        .createWith(
            two,
            1_000.into(),
            TokenSettings::ISSUER_SEES_ALL,
            Proxies::ACCEPT,
        )
        .get()?;
    let open = a.create(two, 1_000.into()).get()?;
    // What is recorded: the rows of the table, as (token, account, number).
    let rows = || -> Vec<(u32, AccountNumber, u8)> {
        chain
            .open::<_, HolderTable>()
            .get_index_pk()
            .iter()
            .map(|r| (r.token, r.account, r.holder))
            .collect()
    };
    // The `HolderSet` events since the last call: (readers, account, number).
    let told = || -> Vec<(Audience, Account, u8)> {
        chain.finish_block();
        chain
            .take_events()
            .into_iter()
            .filter(|e| e.service == Wrapper::SERVICE && e.kind == events::Kind::Ui as u32)
            .filter_map(|e| {
                let (audience, body) = events::unpack(&e.event).expect("a packed event");
                match events::unpack_body(body)
                    .expect("one of this service's events")
                    .1
                {
                    Event::HolderSet {
                        token,
                        account,
                        issuer,
                        holder,
                    } => {
                        assert_eq!((token, issuer), (chosen, alice.value));
                        Some((audience, account, holder))
                    }
                    _ => None,
                }
            })
            .collect()
    };
    let both = Audience::of(&{
        let mut readers = vec![dave.value, alice.value];
        readers.sort_unstable();
        readers
    });
    told();

    // Only the issuer, for each verb; and the account must exist.
    refused(b.allowHolder(chosen, dave), "only the token's owner");
    refused(b.denyHolder(chosen, dave), "only the token's owner");
    refused(b.forgetHolder(chosen, dave), "only the token's owner");
    refused(
        a.allowHolder(chosen, account!("nobody")),
        "account does not exist",
    );
    refused(
        a.denyHolder(chosen, account!("nobody")),
        "account does not exist",
    );
    assert!(rows().is_empty() && told().is_empty());

    // Forgetting where nothing is recorded is nothing.
    a.forgetHolder(chosen, dave).get()?;
    assert!(rows().is_empty() && told().is_empty());

    // Denied: recorded as rejected, both are told, and dave cannot accept.
    a.denyHolder(chosen, dave).get()?;
    assert_eq!(rows(), [(chosen, dave, HOLDER_REJECTED)]);
    assert_eq!(told(), [(both.clone(), dave.value, HOLDER_REJECTED)]);
    refused(d.accept(chosen), "the issuer has rejected this account");
    // The same again says nothing.
    a.denyHolder(chosen, dave).get()?;
    assert!(told().is_empty());

    // Allowed in its place: the one row changes.
    a.allowHolder(chosen, dave).get()?;
    assert_eq!(rows(), [(chosen, dave, HOLDER_APPROVED)]);
    assert_eq!(told(), [(both.clone(), dave.value, HOLDER_APPROVED)]);
    a.allowHolder(chosen, dave).get()?;
    assert!(told().is_empty());

    // Forgotten: the row is removed.
    a.forgetHolder(chosen, dave).get()?;
    assert!(rows().is_empty());
    assert_eq!(told(), [(both.clone(), dave.value, HOLDER_NONE)]);

    // A token that is open to all takes no record, and lets one go.
    refused(a.allowHolder(open, dave), "the token is open to all");
    refused(a.denyHolder(open, dave), "the token is open to all");
    a.forgetHolder(open, dave).get()?;
    a.denyHolder(chosen, dave).get()?;
    a.giveUpProxy(chosen, Proxies::ACCEPT).get()?;
    refused(a.allowHolder(chosen, dave), "the token is open to all");
    told();
    a.forgetHolder(chosen, dave).get()?;
    assert!(rows().is_empty());
    assert_eq!(told(), [(both, dave.value, HOLDER_NONE)]);
    // (And the record that was there no longer binds: open to all.)
    d.accept(chosen).get()?;
    Ok(())
}

/// A query sent as pql by psio's client, which is given the text forms of
/// the custom scalars (psibase's, and `ContentId`): the answer as JSON,
/// and the bytes the service answered with.
fn pql_answer(chain: &Chain, user: AccountNumber, query: &str) -> (serde_json::Value, Vec<u8>) {
    let mut handlers = psibase::schema_handlers();
    handlers
        .add_type::<psibase::services::token_types::ContentId>()
        .expect("ContentId is a custom type");
    handlers
        .add_type::<psibase::services::token_types::TokenName>()
        .expect("TokenName is a custom type");
    handlers
        .add_type::<psibase::services::tokens::Amount>()
        .expect("Amount is a custom type");
    handlers
        .add_type::<psibase::services::tokens::Volume>()
        .expect("Volume is a custom type");
    handlers
        .add_type::<psibase::services::tokens::Tag>()
        .expect("Tag is a custom type");
    let login = chain.login(user, Wrapper::SERVICE).unwrap();
    let mut client = psio::graphql::Client::plain_json();
    let mut wire = Vec::new();
    let answer = client
        .graphql::<String>(
            query,
            &psio::graphql::Variables::new(),
            Some(&handlers),
            |post| {
                let reply = match post {
                    psio::graphql::Post::Schema => chain.get(Wrapper::SERVICE, "/pql-schema"),
                    psio::graphql::Post::Query(body) => chain.post_auth(
                        Wrapper::SERVICE,
                        "/pql",
                        HttpBody {
                            contentType: "application/octet-stream".into(),
                            body: body.to_vec().into(),
                        },
                        &login,
                    ),
                }
                .map_err(|error| error.to_string())?;
                if reply.status != 200 {
                    return Err(format!(
                        "{}: {}",
                        reply.status,
                        String::from_utf8_lossy(&reply.body)
                    ));
                }
                wire = reply.body.to_vec();
                Ok(reply.body.to_vec())
            },
        )
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    (serde_json::from_str(&answer).unwrap(), wire)
}

/// A SETTING IS NAMED BY ITS BIT'S VALUE IN `createWith` AND IN
/// `setTokenConf` ALIKE, on a chain: one call turns on one setting or
/// several, a setting that is on already is nothing new, the event and
/// the stored history say the byte only where it changed, and nothing
/// turns a setting off.
#[psibase::test_case(packages("Tokens"))]
fn a_setting_is_turned_on_by_its_bit_value_as_create_with_takes_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let two = Precision::new(2).unwrap();
    let flags = |token: u32| {
        Wrapper::push(&chain)
            .getToken(token)
            .get()
            .unwrap()
            .unwrap()
            .flags
    };
    // The `TokenFlagsSet` events since the last call: (token, byte).
    let said = || -> Vec<(u32, u8)> {
        chain.finish_block();
        chain
            .take_events()
            .into_iter()
            .filter(|e| e.service == Wrapper::SERVICE && e.kind == events::Kind::Ui as u32)
            .filter_map(|e| {
                let (audience, body) = events::unpack(&e.event).expect("a packed event");
                match events::unpack_body(body)
                    .expect("one of this service's events")
                    .1
                {
                    Event::TokenFlagsSet { token, flags } => {
                        assert_eq!(audience, Audience::Public);
                        Some((token, flags))
                    }
                    _ => None,
                }
            })
            .collect()
    };
    let (recall, freeze, cancel, sees) = (
        TokenSettings::UNRECALLABLE,
        TokenSettings::UNFREEZABLE,
        TokenSettings::UNCANCELLABLE,
        TokenSettings::ISSUER_SEES_ALL,
    );
    assert_eq!((recall.0, freeze.0, cancel.0, sees.0), (1, 2, 4, 16));

    // What a token is created with, and what is turned on later, are the
    // same values and give the same byte.
    let started = a
        .createWith(two, 1_000.into(), freeze | cancel, Proxies::NONE)
        .get()?;
    let token = a.create(two, 1_000.into()).get()?;
    said();

    // Refused, and nothing changes: no bit; a bit that is no setting
    // (alone, and beside one that is); the setting fixed at creation
    // (alone, and beside one that could be turned on); not the issuer.
    for none in [0, 32, 64, 128, 32 | 1] {
        refused(
            a.setTokenConf(token, TokenSettings(none)),
            "no such setting",
        );
    }
    // (8 is the issuer's history of the token: it goes on and off, with
    // `setHistory`, and is no right given up.)
    for history in [8, 8 | 1] {
        refused(
            a.setTokenConf(token, TokenSettings(history)),
            "this setting is turned on and off with setHistory",
        );
    }
    for fixed in [sees, sees | recall] {
        refused(
            a.setTokenConf(token, fixed),
            "this setting is fixed when the token is created",
        );
    }
    refused(b.setTokenConf(token, recall), "only the token's owner");
    assert_eq!(flags(token), TokenSettings::NONE);
    assert!(said().is_empty());

    // Several in one call.
    a.setTokenConf(token, freeze | cancel).get()?;
    assert_eq!(flags(token), freeze | cancel);
    assert_eq!(flags(token), flags(started));
    assert_eq!(said(), [(token, (freeze | cancel).0)]);
    // On already, alone or together: nothing written, nothing said.
    a.setTokenConf(token, freeze).get()?;
    a.setTokenConf(token, cancel | freeze).get()?;
    assert!(said().is_empty());
    // One more, beside two that are on: one event, with the whole byte.
    a.setTokenConf(token, recall | freeze | cancel).get()?;
    assert_eq!(flags(token), recall | freeze | cancel);
    assert_eq!(said(), [(token, 7)]);
    // The rights are gone, each by its own bit.
    refused(a.cancel(token, 0), "token is uncancellable");
    a.accept(token).trace.error_text();
    refused(
        a.freeze(token, Address::own(alice), true),
        "token is unfreezable",
    );

    // A token that may still proxy anything keeps its issuer's rights.
    let proxied = a.createWith(two, 1_000.into(), sees, Proxies::READ).get()?;
    refused(
        a.setTokenConf(proxied, cancel),
        "give up every proxy right first",
    );
    a.giveUpProxy(proxied, Proxies::READ).get()?;
    a.setTokenConf(proxied, cancel).get()?;
    assert_eq!(flags(proxied), sees | cancel);
    Ok(())
}

/// THE BYTES OF THE INTERFACE HAVE NAMES, AND ARE STILL ONE BYTE: an
/// address's type (`Kind`, whose four owned values have names of their
/// own), a transfer's flags, a row's terms and orders, a token's settings
/// and what it routes to its issuer.
#[psibase::test_case(packages("Tokens"))]
fn the_bytes_of_the_interface_have_names_and_are_one_byte(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // One byte in PSSZ and in a key; a number in JSON.
    assert_eq!(psio::to_pssz(&Kind::FIRST_FREE), [16]);
    assert_eq!(psio::to_key(&Kind::FIRST_FREE), psio::to_key(&16u8));
    assert_eq!(psio::to_json(&Kind::FIRST_FREE), "16");
    assert_eq!(psio::from_json::<Kind>("255").unwrap(), Kind(255));
    assert_eq!(
        psio::to_pssz(&(Terms::KEEP_ZERO | Terms::TRUSTEE_WITHDRAWS)),
        [0x21]
    );
    assert_eq!(psio::to_pssz(&Orders::FROZEN), [4]);
    assert_eq!(psio::to_pssz(&TransferFlags::BY_ISSUER), [128]);
    assert_eq!(psio::to_pssz(&TokenSettings::ISSUER_SEES_ALL), [16]);
    assert_eq!(psio::to_pssz(&Proxies::READ), [8]);
    assert_eq!(psio::to_json(&(Proxies::READ | Proxies::ACCEPT)), "10");
    // An address is its members' bytes and nothing else: the kind is the
    // one byte after the two accounts, and the tag's eight follow it.
    let address = Address {
        trustee: account!("alice"),
        beneficiary: account!("bob"),
        kind: Kind(17),
        tag: Tag::NONE,
    };
    let packed = psio::to_pssz(&address);
    let mut plain = Vec::new();
    plain.extend_from_slice(&account!("alice").value.to_le_bytes());
    plain.extend_from_slice(&account!("bob").value.to_le_bytes());
    plain.push(17);
    plain.extend_from_slice(&0u64.to_le_bytes());
    assert_eq!(packed, plain, "{packed:?}");

    // THE VALUES: the four the service owns, by name; 4 to 15 reserved;
    // from 16 the trustee's own.
    assert_eq!(
        (
            Kind::NONE.0,
            Kind::WAITING.0,
            Kind::UNISSUED.0,
            Kind::RETIRED.0
        ),
        (kind::NONE, kind::WAITING, kind::UNISSUED, kind::RETIRED)
    );
    assert_eq!(Kind::FIRST_FREE.0, kind::FIRST_FREE);
    for (value, name, text) in [
        (0u8, KindName::None, "\"none\""),
        (1, KindName::Waiting, "\"waiting\""),
        (2, KindName::Unissued, "\"unissued\""),
        (3, KindName::Retired, "\"retired\""),
    ] {
        assert_eq!(Kind(value).name(), Some(name));
        assert_eq!(Kind::from(name), Kind(value));
        assert_eq!(psio::to_pssz(&name), [value]);
        assert_eq!(psio::to_json(&name), text);
    }
    for value in 4..=255u8 {
        assert_eq!(Kind(value).name(), None, "{value}");
        assert_eq!(Kind(value).is_reserved(), value < 16, "{value}");
        assert_eq!(Kind(value).is_trustees(), value >= 16, "{value}");
    }
    assert!(psio::from_pssz::<KindName>(&[4]).is_err());
    // The bits are the rules' own (`tokens_core`).
    assert_eq!(
        (
            TransferFlags::PROVE.0,
            TransferFlags::WAIT.0,
            TransferFlags::BY_ISSUER.0
        ),
        (flag::PROVE, flag::WAIT, flag::BY_ISSUER)
    );
    assert_eq!(
        [
            Terms::TRUSTEE_WITHDRAWS.0,
            Terms::BENEFICIARY_WITHDRAWS.0,
            Terms::ANYONE_DEPOSITS.0,
            Terms::REFUSES.0,
            Terms::KEEP_ZERO.0,
            Terms::ALL_OR_NOTHING.0
        ],
        [
            terms::TRUSTEE_WITHDRAWS,
            terms::BENEFICIARY_WITHDRAWS,
            terms::ANYONE_DEPOSITS,
            terms::REFUSES,
            terms::KEEP_ZERO,
            terms::ALL_OR_NOTHING
        ]
    );
    assert_eq!(
        (
            Orders::TRUSTEE_PROVES.0,
            Orders::BENEFICIARY_PROVES.0,
            Orders::FROZEN.0
        ),
        (
            orders::TRUSTEE_PROVES,
            orders::BENEFICIARY_PROVES,
            orders::FROZEN
        )
    );
    assert_eq!(
        (
            Proxies::TRANSFER.0,
            Proxies::ACCEPT.0,
            Proxies::SET_UP.0,
            Proxies::READ.0
        ),
        (
            tokens_core::proxy::TRANSFER,
            tokens_core::proxy::ACCEPT,
            tokens_core::proxy::SET_UP,
            tokens_core::proxy::READ
        )
    );

    // THE SERVICE'S SCHEMA names each of them.
    let schema = <Wrapper as psibase::ToServiceSchema>::schema();
    for name in [
        "Kind",
        "TransferFlags",
        "Terms",
        "Orders",
        "TokenSettings",
        "Proxies",
    ] {
        assert!(
            schema.types.get(name).is_some(),
            "the service's schema has no type named {name}"
        );
    }

    // ON A CHAIN. Alice holds a token; she sends bob some, which waits;
    // she opens an escrow of a kind of her own for bob.
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a.create(Precision::new(2).unwrap(), 1_000.into()).get()?;
    a.mint(token, 100.into(), "".into()).get()?;
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        5.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let pocket = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind::FIRST_FREE,
        tag: Tag::NONE,
    };
    a.setOffer(
        token,
        Kind::FIRST_FREE,
        Some(Terms::TRUSTEE_WITHDRAWS | Terms::KEEP_ZERO),
    )
    .get()?;
    assert_eq!(
        a.getOffer(token, alice, Kind::FIRST_FREE).get()?,
        Some(Terms::TRUSTEE_WITHDRAWS | Terms::KEEP_ZERO)
    );
    assert_eq!(a.getOffer(token, alice, Kind(17)).get()?, None);
    a.transfer(
        token,
        Address::own(alice),
        pocket.clone(),
        7.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let held = a.getEscrow(token, pocket.clone()).get()?;
    assert_eq!(
        (held.amount.value, held.terms, held.orders, held.exists),
        (
            7,
            Terms::TRUSTEE_WITHDRAWS | Terms::KEEP_ZERO,
            Orders::NONE,
            true
        )
    );
    // 4 to 15 are reserved: no address has such a kind, and none is
    // offered; 1 to 3 are never offered either.
    for reserved in [4u8, 9, 15] {
        let mut to = pocket.clone();
        to.kind = Kind(reserved);
        refused(
            a.transfer(
                token,
                Address::own(alice),
                to,
                1.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            ),
            "not an address",
        );
    }
    for owned in [1u8, 2, 3, 4, 15] {
        refused(
            a.setOffer(token, Kind(owned), Some(Terms::TRUSTEE_WITHDRAWS)),
            "this kind of address cannot be named here",
        );
    }
    chain.finish_block();

    // THE QUERY SCHEMA names them too, and says the NAME of an address's
    // type beside the byte where the service owns it.
    let schema = chain.get(Wrapper::SERVICE, "/pql-schema")?.body.to_vec();
    for name in [
        "Kind",
        "KindName",
        "TransferFlags",
        "Terms",
        "Orders",
        "TokenSettings",
        "Proxies",
        "kindName",
    ] {
        assert!(
            schema.windows(name.len()).any(|w| w == name.as_bytes()),
            "the query schema does not name {name}"
        );
    }
    let ask = |user: AccountNumber, query: &str| pql_answer(&chain, user, query).0;
    let mine = ask(
        bob,
        "{ mine(user: \"bob\") { edges { node { trustee kind kindName terms orders } } } }",
    );
    let rows: Vec<(String, u64, serde_json::Value, u64)> = mine["data"]["mine"]["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("{mine}"))
        .iter()
        .map(|edge| {
            let n = &edge["node"];
            (
                n["trustee"].as_str().unwrap().to_string(),
                n["kind"].as_u64().unwrap(),
                n["kindName"].clone(),
                n["terms"].as_u64().unwrap(),
            )
        })
        .collect();
    // (What waits for bob, of the kind the service owns; and what alice
    // keeps for him under a kind of her own, which has no name here.)
    assert!(
        rows.contains(&(
            "alice".into(),
            1,
            serde_json::json!("waiting"),
            u64::from(terms::WAITING)
        )),
        "{rows:?}"
    );
    assert!(
        rows.contains(&("alice".into(), 16, serde_json::Value::Null, 0x21)),
        "{rows:?}"
    );
    let at = |kind: u8| {
        ask(
            alice,
            &format!("{{ address(tokenId: {token}, trustee: \"alice\", beneficiary: \"alice\", kind: {kind}, tag: \"0\") {{ kind kindName amount }} }}"),
        )
    };
    let named = |kind: u8| {
        let row = at(kind)["data"]["address"].clone();
        (
            row["kind"].as_u64(),
            row["kindName"].as_str().map(str::to_string),
            digits(&row["amount"]),
        )
    };
    assert_eq!(
        named(0),
        (Some(0), Some("none".to_string()), "88".to_string())
    );
    assert_eq!(
        named(2),
        (Some(2), Some("unissued".to_string()), "900".to_string())
    );
    assert_eq!(
        named(3),
        (Some(3), Some("retired".to_string()), "0".to_string())
    );
    // An offer's terms, and a token's settings and proxies: their bytes.
    let offered = ask(
        bob,
        &format!("{{ offer(tokenId: {token}, account: \"alice\", kind: 16) token(tokenId: {token}) {{ flags proxies mayProxy }} }}"),
    );
    assert_eq!(
        offered["data"],
        serde_json::json!({ "offer": 0x21, "token": { "flags": 0, "proxies": 0, "mayProxy": 0 } })
    );
    Ok(())
}

/// A 128-BIT NUMBER IS ONE MEMBER OF A ROW: a token's volumes, which are
/// sums of 64-bit amounts and outgrow 64 bits, are stored and read back
/// whole through the real table.
#[psibase::test_case(packages("Tokens"))]
fn a_volume_above_64_bits_is_one_number_in_the_tokens_record(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, keeper) = (account!("alice"), account!("bob"), account!("keeper"));
    for account in [alice, bob, keeper] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let k = Wrapper::push_from(&chain, keeper);
    let all = u64::MAX;
    let token = a.create(Precision::new(0).unwrap(), all.into()).get()?;
    for who in [&b, &k] {
        who.accept(token).get()?;
        who.setState(token, State::Accept as u8).get()?;
    }
    a.setState(token, State::Accept as u8).get()?;
    a.mint(token, all.into(), "".into()).get()?;
    let record = || {
        chain
            .open::<_, TokenTable>()
            .get_index_pk()
            .get(&token)
            .unwrap()
    };
    let send = |from: AccountNumber, to: Address, amount: u64| {
        Wrapper::push_from(&chain, from)
            .transfer(
                token,
                Address::own(from),
                to,
                amount.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
            .get()
    };
    // The whole supply changes hands three times: three times 2^64 - 1.
    send(alice, Address::own(bob), all)?;
    assert_eq!(record().volume, u128::from(all));
    send(bob, Address::own(alice), all)?;
    let twice = 2 * u128::from(all);
    assert!(twice > u128::from(u64::MAX));
    assert_eq!(record().volume, twice);
    send(alice, Address::own(bob), all)?;
    let thrice = 3 * u128::from(all);
    assert_eq!((record().transfers, record().volume), (3, thrice));
    assert_eq!(thrice >> 64, 2);
    // And the custody volume: bob gives it into a keeper's keeping for
    // himself and takes it out again, twice (the same account's funds,
    // another trustee: custody moves, not transfers).
    let kept = Address {
        trustee: keeper,
        beneficiary: bob,
        kind: Kind::FIRST_FREE,
        tag: Tag::NONE,
    };
    k.setOffer(
        token,
        Kind::FIRST_FREE,
        Some(Terms::TRUSTEE_WITHDRAWS | Terms::BENEFICIARY_WITHDRAWS),
    )
    .get()?;
    for _ in 0..2 {
        send(bob, kept.clone(), all)?;
        b.transfer(
            token,
            kept.clone(),
            Address::own(bob),
            all.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    }
    let row = record();
    assert_eq!((row.transfers, row.volume), (3, thrice));
    assert_eq!((row.moves, row.moved), (4, 4 * u128::from(all)));
    assert!(row.moved > u128::from(u64::MAX));

    // In the stored value each is its 16 bytes, low byte first, once.
    let stored = psio::to_pssz(&row);
    for number in [row.volume, row.moved] {
        let bytes = number.to_le_bytes();
        assert_eq!(
            stored.windows(16).filter(|w| *w == bytes).count(),
            1,
            "{stored:?}"
        );
    }
    // What the service itself reads back is the same number: the next
    // movement adds to it.
    send(bob, Address::own(alice), 1)?;
    assert_eq!(record().volume, thrice + 1);
    // And a reader of the public totals is told it whole: the scalar
    // `Volume` is the 16 bytes on the wire, and its text form is every
    // digit, in a string. (Read here by psio's client, which is given
    // the scalar as a client's host is. The node's own text door writes
    // a volume it does not know the text form of as a JSON number, which
    // does not keep these digits: `Volume` has to be made known there.)
    chain.finish_block();
    let (reply, wire) = pql_answer(
        &chain,
        alice,
        &format!(
            "{{ tokenStats(tokenId: {token}) {{ transfers volume custodyMoves custodyVolume }} }}"
        ),
    );
    for number in [thrice + 1, 4 * u128::from(all)] {
        assert!(
            wire.windows(16).any(|w| w == number.to_le_bytes()),
            "{wire:?}"
        );
    }
    assert_eq!(
        reply["data"]["tokenStats"],
        serde_json::json!({
            "transfers": 4,
            "volume": (thrice + 1).to_string(),
            "custodyMoves": 4,
            "custodyVolume": (4 * u128::from(all)).to_string(),
        }),
        "{reply}"
    );
    Ok(())
}

/// EVERY FIELD THAT READS ONE THING BY ITS KEY HAS A LIST FORM: up to 100
/// keys, answered in the order asked, null where there is none; and what
/// the single form refuses, the list form refuses WHOLE (an entry is
/// never null because it may not be read).
#[psibase::test_case(packages("Tokens"))]
fn the_list_forms_answer_in_the_order_asked_and_refuse_what_the_single_form_refuses(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::token_types::TokenName;
    let (alice, bob, carol, dave) = (
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("dave"),
    );
    for account in [alice, bob, carol, dave] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let two = Precision::new(2).unwrap();
    let usd = a
        .createNamed(
            two,
            1_000_000.into(),
            TokenSettings::NONE,
            Proxies::NONE,
            TokenName::from_exact("usd").unwrap(),
        )
        .get()?;
    let plain = a.create(two, 5_000.into()).get()?;
    // A token whose issuer approves its holders: the record `holder` reads.
    let chosen = a
        .createWith(
            two,
            1_000.into(),
            TokenSettings::ISSUER_SEES_ALL,
            Proxies::ACCEPT,
        )
        .get()?;
    a.denyHolder(chosen, dave).get()?;
    a.allowHolder(chosen, carol).get()?;
    a.mint(usd, 10_000.into(), "".into()).get()?;
    let b = Wrapper::push_from(&chain, bob);
    b.accept(usd).get()?;
    b.setState(usd, State::Accept as u8).get()?;
    let pay = |to: Address, amount: u64| {
        a.transfer(
            usd,
            Address::own(alice),
            to,
            amount.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
    };
    // Bob's balance, and two escrows alice keeps for him: one with a tag
    // above 2^63, one with none.
    let high = Tag(0xf000_0000_0000_0009);
    let tagged = Address {
        trustee: alice,
        beneficiary: bob,
        kind: Kind(kind::FIRST_FREE),
        tag: high,
    };
    let untagged = Address {
        tag: Tag::NONE,
        ..tagged
    };
    pay(Address::own(bob), 11)?;
    pay(tagged, 22)?;
    pay(untagged, 33)?;
    chain.finish_block();

    let ask = |user: AccountNumber, query: &str| -> serde_json::Value {
        let login = chain.login(user, Wrapper::SERVICE).unwrap();
        chain
            .graphql_auth(Wrapper::SERVICE, &format!("query {{ {query} }}"), &login)
            .unwrap()
    };
    let refusal = |reply: &serde_json::Value| {
        reply["errors"][0]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    // An address as a query written as text names it.
    let key = |trustee: &str, beneficiary: &str, kind: u8, tag: u64| {
        format!("{{trustee: \"{trustee}\", beneficiary: \"{beneficiary}\", kind: {kind}, tag: \"{tag}\"}}")
    };
    let k = kind::FIRST_FREE;

    // ---- addresses ----
    // In the order asked, an address given twice answered twice, null
    // where nothing is stored (an escrow of another kind).
    let keys = [
        key("alice", "bob", k, 0),
        key("bob", "bob", 0, 0),
        key("alice", "bob", k + 1, 0),
        key("alice", "bob", k, high.0),
        key("bob", "bob", 0, 0),
    ];
    let query = format!(
        "addresses(tokenId: {usd}, keys: [{}]) {{ trustee beneficiary kind tag amount }}",
        keys.join(", ")
    );
    let reply = ask(bob, &query);
    assert!(reply.get("errors").is_none(), "{reply}");
    let rows = reply["data"]["addresses"]
        .as_array()
        .expect("a list")
        .clone();
    let amounts: Vec<Option<String>> = rows
        .iter()
        .map(|row| (!row.is_null()).then(|| digits(&row["amount"])))
        .collect();
    assert_eq!(
        amounts,
        [
            Some("33".to_string()),
            Some("11".to_string()),
            None,
            Some("22".to_string()),
            Some("11".to_string())
        ],
        "{reply}"
    );
    assert_eq!(
        (
            rows[3]["trustee"].as_str(),
            rows[3]["beneficiary"].as_str(),
            tag_of(&rows[3]["tag"])
        ),
        (Some("alice"), Some("bob"), high),
        "{reply}"
    );
    // Each entry is what the single form answers.
    let single = ask(
        bob,
        &format!("address(tokenId: {usd}, trustee: \"alice\", beneficiary: \"bob\", kind: {k}, tag: \"{}\") {{ trustee beneficiary kind tag amount }}", high.0),
    );
    assert_eq!(single["data"]["address"], rows[3], "{single}");
    // The trustee of the two escrows is no party of bob's own balance:
    // the same list refuses her (below: what a refusal is). She reads
    // the escrows; and the same query sent as pql (the keys as 25 bytes
    // each) answers the same.
    let escrows = format!(
        "addresses(tokenId: {usd}, keys: [{}, {}]) {{ amount tag }}",
        key("alice", "bob", k, high.0),
        key("alice", "bob", k, 0)
    );
    let (as_pql, _) = pql_answer(&chain, alice, &format!("{{ {escrows} }}"));
    assert!(as_pql.get("errors").is_none(), "{as_pql}");
    let pql_rows = as_pql["data"]["addresses"].as_array().expect("a list");
    assert_eq!(
        pql_rows
            .iter()
            .map(|row| digits(&row["amount"]))
            .collect::<Vec<_>>(),
        ["22", "33"],
        "{as_pql}"
    );
    assert_eq!(tag_of(&pql_rows[0]["tag"]), high, "{as_pql}");
    // An empty list is answered with an empty list.
    assert_eq!(
        ask(
            bob,
            &format!("addresses(tokenId: {usd}, keys: []) {{ amount }}")
        )["data"]["addresses"],
        serde_json::json!([])
    );
    // ONE ENTRY THE ASKER MAY NOT READ REFUSES THE WHOLE FIELD: alice's
    // own balance is not bob's to read, though the other two are his.
    let mixed = ask(
        bob,
        &format!(
            "addresses(tokenId: {usd}, keys: [{}, {}, {}]) {{ amount }}",
            key("bob", "bob", 0, 0),
            key("alice", "alice", 0, 0),
            key("alice", "bob", k, 0)
        ),
    );
    assert!(
        refusal(&mixed).starts_with("permission denied: an address is read by its trustee"),
        "{mixed}"
    );
    assert!(
        mixed["data"]["addresses"].is_null(),
        "nothing of it is answered: {mixed}"
    );
    // (As the single form refuses that address.)
    let one = ask(bob, &format!("address(tokenId: {usd}, trustee: \"alice\", beneficiary: \"alice\", kind: 0, tag: \"0\") {{ amount }}"));
    assert_eq!(refusal(&one), refusal(&mixed));
    // Nobody signed in to the wallet's host is no party of anything.
    let stranger = ask(carol, &query);
    assert!(
        refusal(&stranger).starts_with("permission denied"),
        "{stranger}"
    );
    // What is no address refuses it too: a tag with kind 0.
    let bad = ask(
        bob,
        &format!(
            "addresses(tokenId: {usd}, keys: [{}, {}]) {{ amount }}",
            key("bob", "bob", 0, 0),
            key("bob", "bob", 0, 7)
        ),
    );
    assert_eq!(refusal(&bad), "not an address", "{bad}");
    // AT MOST 100: exactly 100 are answered, one more is refused.
    let many = |count: usize| {
        let keys: Vec<String> = (0..count).map(|_| key("bob", "bob", 0, 0)).collect();
        ask(
            bob,
            &format!(
                "addresses(tokenId: {usd}, keys: [{}]) {{ amount }}",
                keys.join(", ")
            ),
        )
    };
    let full = many(100);
    assert_eq!(
        full["data"]["addresses"].as_array().map(Vec::len),
        Some(100),
        "{full}"
    );
    assert_eq!(refusal(&many(101)), "at most 100 addresses per query");

    // ---- tokens, tokensStats ----
    let reply = ask(carol, &format!("tokens(ids: [{plain}, 999, {usd}, {plain}]) {{ id }} tokensStats(ids: [{usd}, 999, {plain}]) {{ transfers issued holders }}"));
    assert!(reply.get("errors").is_none(), "{reply}");
    assert_eq!(
        reply["data"]["tokens"],
        serde_json::json!([{ "id": plain }, null, { "id": usd }, { "id": plain }])
    );
    let stats = reply["data"]["tokensStats"].as_array().expect("a list");
    assert_eq!(stats.len(), 3, "{reply}");
    assert!(stats[1].is_null(), "{reply}");
    // (Each entry is `tokenStats` of that token.)
    let each = ask(carol, &format!("a: tokenStats(tokenId: {usd}) {{ transfers issued holders }} b: tokenStats(tokenId: {plain}) {{ transfers issued holders }}"));
    assert_eq!(
        (&stats[0], &stats[2]),
        (&each["data"]["a"], &each["data"]["b"]),
        "{reply}"
    );
    assert_eq!(digits(&stats[0]["issued"]), "10000");
    assert_eq!(digits(&stats[2]["issued"]), "0");
    let ids = |count: usize| vec!["1"; count].join(", ");
    assert_eq!(
        refusal(&ask(
            carol,
            &format!("tokensStats(ids: [{}]) {{ holders }}", ids(101))
        )),
        "at most 100 tokens per query"
    );
    assert_eq!(
        refusal(&ask(
            carol,
            &format!("tokens(ids: [{}]) {{ id }}", ids(101))
        )),
        "at most 100 tokens per query"
    );

    // ---- tokensByName ----
    // (Asked through psio's client, which is given the text form of a
    // token's name as a client's host is: the node's own text door does
    // not read a `TokenName` from its text until it is made known there,
    // which is also why `an_issuer_names_its_token_...` waits.)
    let ask =
        |user: AccountNumber, query: &str| pql_answer(&chain, user, &format!("{{ {query} }}")).0;
    let name = |issuer: &str, name: &str| format!("{{issuer: \"{issuer}\", name: \"{name}\"}}");
    let reply = ask(
        carol,
        &format!(
            "tokensByName(names: [{}, {}, {}, {}]) {{ id label }}",
            name("alice", "nope"),
            name("alice", "usd"),
            name("bob", "usd"),
            name("alice", "usd")
        ),
    );
    assert!(reply.get("errors").is_none(), "{reply}");
    assert_eq!(
        reply["data"]["tokensByName"],
        serde_json::json!([null, { "id": usd, "label": "alice.usd" }, null, { "id": usd, "label": "alice.usd" }])
    );
    let names: Vec<String> = (0..101).map(|_| name("alice", "usd")).collect();
    assert_eq!(
        refusal(&ask(
            carol,
            &format!("tokensByName(names: [{}]) {{ id }}", names.join(", "))
        )),
        "at most 100 names per query"
    );

    // ---- holderStates ----
    // The issuer asks about anybody, in the order asked; every entry has
    // an answer.
    let ask = |user: AccountNumber, query: &str| -> serde_json::Value {
        let login = chain.login(user, Wrapper::SERVICE).unwrap();
        chain
            .graphql_auth(Wrapper::SERVICE, &format!("query {{ {query} }}"), &login)
            .unwrap()
    };
    let states = |user: AccountNumber, accounts: &[&str]| {
        let list: Vec<String> = accounts.iter().map(|a| format!("\"{a}\"")).collect();
        ask(
            user,
            &format!(
                "holderStates(tokenId: {chosen}, accounts: [{}])",
                list.join(", ")
            ),
        )
    };
    let reply = states(alice, &["bob", "dave", "carol", "dave"]);
    assert_eq!(
        reply["data"]["holderStates"],
        serde_json::json!(["none", "rejected", "approved", "rejected"]),
        "{reply}"
    );
    // An account asks about itself, and only itself.
    assert_eq!(
        states(dave, &["dave"])["data"]["holderStates"],
        serde_json::json!(["rejected"])
    );
    let other = states(dave, &["dave", "carol"]);
    assert!(
        refusal(&other).starts_with("permission denied: what an issuer recorded"),
        "{other}"
    );
    assert!(other["data"]["holderStates"].is_null(), "{other}");
    let crowd: Vec<&str> = vec!["dave"; 101];
    assert_eq!(
        refusal(&states(alice, &crowd)),
        "at most 100 accounts per query"
    );
    Ok(())
}

/// THE VALUES OF THE QUERY SCHEMA HAVE NAMED TYPES, the same in an answer
/// and in an argument: no amount, account, token number, tag or time is a
/// bare `String` or `Int` there; and each is answered in its text form.
#[psibase::test_case(packages("Tokens"))]
fn the_schemas_values_have_named_types_and_their_text_forms(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .create(Precision::new(3).unwrap(), 1_000_000.into())
        .get()?;
    a.mint(token, 5_000.into(), "".into()).get()?;
    let data = psio::pjson::to_pjson(&vec![7u32, 11]);
    a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        40.into(),
        Memo::new("for bob".into()).unwrap(),
        data.clone(),
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    chain.finish_block();

    // THE SCHEMA, as the service publishes it (written as GraphQL by the
    // node's door).
    let sdl = String::from_utf8_lossy(&chain.get(Wrapper::SERVICE, "/graphql")?.body).to_string();
    let squeezed: String = sdl.split_whitespace().collect::<Vec<_>>().join(" ");
    for scalar in [
        "TokenId",
        "Amount",
        "Volume",
        "AccountNumber",
        "TokenName",
        "ContentId",
        "Precision",
        "Kind",
        "KindName",
        "Tag",
        "Seq",
        "Terms",
        "Orders",
        "TokenSettings",
        "Proxies",
        "TransferFlags",
        "TransferData",
        "Day",
        "HolderState",
        "Address",
        "IssuerName",
    ] {
        assert!(
            squeezed.contains(&format!("scalar {scalar}")),
            "scalar {scalar}: {sdl}"
        );
    }
    // Members and arguments, by their types.
    for typed in [
        // A token.
        "id: TokenId!",
        "precision: Precision!",
        "flags: TokenSettings!",
        "mayProxy: Proxies!",
        "issuer: AccountNumber!",
        "issued: Amount!",
        "maxIssued: Amount!",
        "name: TokenName",
        "icon: ContentId",
        // A row.
        "tokenId: TokenId!",
        "trustee: AccountNumber!",
        "beneficiary: AccountNumber!",
        "kind: Kind!",
        "tag: Tag!",
        "amount: Amount!",
        "terms: Terms!",
        "orders: Orders!",
        // A movement: an entry of the history log, under its number.
        "seq: Seq!",
        "from: Address!",
        "to: Address!",
        "time: DateTime!",
        "waited: Transfer",
        "transfer(user: AccountNumber!, seq: Seq!): Transfer",
        "transfers(user: AccountNumber!, seqs: [Seq!]!): [Transfer]",
        "flags: TransferFlags!",
        "data: TransferData!",
        // Totals.
        "volume: Volume!",
        "custodyVolume: Volume!",
        "day: Day!",
        // Arguments, and answers that are one value (a field that can
        // refuse is null where it does).
        "ids: [TokenId!]!",
        "name: TokenName!",
        "address(tokenId: TokenId!, trustee: AccountNumber!, beneficiary: AccountNumber!, kind: Kind!, tag: Tag!): AddressRow",
        "addresses(tokenId: TokenId!, keys: [Address!]!): [AddressRow]",
        "offer(tokenId: TokenId!, account: AccountNumber!, kind: Kind!): Terms",
        "tokensByName(names: [IssuerName!]!): [Token]",
        "holder(tokenId: TokenId!, account: AccountNumber!): HolderState",
        "holderStates(tokenId: TokenId!, accounts: [AccountNumber!]!): [HolderState!]",
    ] {
        assert!(squeezed.contains(typed), "{typed}: {sdl}");
    }
    // A time is a time: the schema's scalar `DateTime`, the whole name
    // (psio's own naming of a time point; NOT `DateTimeSeconds_u32`, which is
    // what the SDK's `BlockTime` is called in an async-graphql schema),
    // and nullable: null while the token is not cancelled.
    assert!(
        squeezed.contains("scalar DateTime "),
        "scalar DateTime: {sdl}"
    );
    assert!(
        squeezed.contains("cancelled: DateTime ") || squeezed.contains("cancelled: DateTime}"),
        "cancelled is a nullable time, `DateTime`: {sdl}"
    );
    // NOTHING WITH A MEANING IS A BARE STRING OR NUMBER: of the members
    // named here, none is declared `String` or `Int`.
    for member in [
        "id",
        "precision",
        "issuer",
        "issued",
        "retired",
        "maxIssued",
        "tokenId",
        "trustee",
        "beneficiary",
        "kind",
        "tag",
        "amount",
        "terms",
        "orders",
        "seq",
        "from",
        "to",
        "time",
        "volume",
        "custodyVolume",
        "day",
        "cancelled",
        "data",
        "by",
    ] {
        for bare in ["String", "Int", "UInt64"] {
            for form in [format!(" {member}: {bare}!"), format!(" {member}: {bare} ")] {
                assert!(!squeezed.contains(&form), "{form}: {sdl}");
            }
        }
    }

    // THE TEXT FORMS, in an answer written as text.
    let ask = |user: AccountNumber, query: &str| -> serde_json::Value {
        let login = chain.login(user, Wrapper::SERVICE).unwrap();
        let reply: serde_json::Value = chain
            .graphql_auth(Wrapper::SERVICE, &format!("query {{ {query} }}"), &login)
            .unwrap();
        assert!(reply.get("errors").is_none(), "{query}: {reply}");
        reply["data"].clone()
    };
    let seen = flat(ask(
        alice,
        &format!("token(tokenId: {token}) {{ id precision issuer issued maxIssued cancelled }} history(user: \"alice\", tokenId: {token}, last: 1) {{ edges {{ node {{ {MOVES} }} }} }}"),
    ));
    let t = &seen["token"];
    assert_eq!(
        (
            t["id"].as_u64(),
            t["precision"].as_u64(),
            t["issuer"].as_str()
        ),
        (Some(u64::from(token)), Some(3), Some("alice")),
        "{seen}"
    );
    assert_eq!(
        (digits(&t["issued"]), digits(&t["maxIssued"])),
        ("5000".to_string(), "1000000".to_string())
    );
    assert!(t["cancelled"].is_null(), "not cancelled: {seen}");
    let moved = &seen["history"]["edges"][0]["node"];
    assert_eq!(
        (
            moved["tokenId"].as_u64(),
            moved["a"].as_str(),
            moved["d"].as_str(),
            digits(&moved["amount"])
        ),
        (
            Some(u64::from(token)),
            Some("alice"),
            Some("bob"),
            "40".to_string()
        ),
        "{seen}"
    );
    // A transfer's data: its bytes.
    assert_eq!(bytes_of(&moved["data"]), data, "{seen}");
    // AN AMOUNT'S OWN TEXT FORM, for a reader that is given the scalar
    // (psio's client here, as a client's host is): its digits in a
    // string, where its 8 bytes were on the wire.
    let (as_pql, wire) = pql_answer(
        &chain,
        alice,
        &format!("{{ token(tokenId: {token}) {{ issued maxIssued }} }}"),
    );
    assert_eq!(
        as_pql["data"]["token"],
        serde_json::json!({ "issued": "5000", "maxIssued": "1000000" }),
        "{as_pql}"
    );
    assert!(
        wire.windows(8).any(|w| w == 5_000u64.to_le_bytes())
            && wire.windows(8).any(|w| w == 1_000_000u64.to_le_bytes()),
        "{wire:?}"
    );
    assert_eq!(tag_of(&moved["fromTag"]), Tag::NONE);
    // A TRANSFER'S NUMBER (`Seq`): its decimal digits in a string in
    // text, always; its 8 bytes on the wire.
    let seq: u64 = moved["seq"]
        .as_str()
        .unwrap_or_else(|| panic!("a number is its digits in a string: {seen}"))
        .parse()
        .unwrap();
    // (Its high half is its block's time; a test chain's clock starts near 1970.)
    assert!(Seq(seq).seconds() > 0, "{seq}");
    let (as_pql, wire) = pql_answer(
        &chain,
        alice,
        &format!("{{ transfer(user: \"alice\", seq: \"{seq}\") {{ seq memo }} }}"),
    );
    assert_eq!(
        as_pql["data"]["transfer"],
        serde_json::json!({ "seq": seq.to_string(), "memo": "for bob" }),
        "{as_pql}"
    );
    assert!(wire.windows(8).any(|w| w == seq.to_le_bytes()), "{wire:?}");

    // A CANCELLED TOKEN'S TIME: the time from which it may be swept, as
    // an RFC 3339 time, which is the token record's `cancelled` seconds.
    a.cancel(token, 3).get()?;
    chain.finish_block();
    let deadline = chain
        .open::<_, TokenTable>()
        .get_index_pk()
        .get(&token)
        .unwrap()
        .cancelled;
    assert_ne!(deadline, 0);
    let seen = ask(alice, &format!("token(tokenId: {token}) {{ cancelled }}"));
    let text = seen["token"]["cancelled"]
        .as_str()
        .expect("a time, as text");
    let time: psibase::BlockTime = text.parse().expect("an RFC 3339 time");
    assert_eq!(time.ticks(), deadline, "{text}");
    Ok(())
}

/// THAT AN ACCOUNT ACCEPTED A TOKEN IS STATE, NOT STORED HISTORY: the
/// account's balance row is the record, and the pages are told by the UI
/// event `Accepted`. AND NO EVENT OF THIS SERVICE IS A HISTORY EVENT ANY
/// MORE: a transfer emits its UI event (with the transfer's number) and,
/// where it is proven, a merkle event; what is kept of it is its row in
/// the history log, with its memo.
#[psibase::test_case(packages("Tokens"))]
fn an_acceptance_is_a_balance_row_and_a_ui_event_and_no_event_is_stored_history(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::ToServiceSchema;
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let token = a.create(Precision::new(2).unwrap(), 1_000.into()).get()?;
    chain.finish_block();
    chain.take_events();

    Wrapper::push_from(&chain, bob).accept(token).get()?;
    chain.finish_block();
    let ours = |chain: &Chain| -> Vec<EmittedEvent> {
        chain
            .take_events()
            .into_iter()
            .filter(|e| e.service == Wrapper::SERVICE)
            .collect()
    };
    let told = |emitted: &[EmittedEvent]| -> Vec<Event> {
        emitted
            .iter()
            .filter(|e| e.kind == events::Kind::Ui as u32)
            .map(|e| {
                let (_, body) = events::unpack(&e.event).expect("a packed event");
                events::unpack_body(body)
                    .expect("one of this service's events")
                    .1
            })
            .collect()
    };
    let emitted = ours(&chain);
    // The pages are told, once.
    let said = told(&emitted);
    assert!(
        matches!(said[..], [Event::Accepted { token: t, account, .. }] if t == token && account == bob.value),
        "{said:?}"
    );
    // Nothing is stored for it.
    assert_eq!(
        emitted
            .iter()
            .filter(|e| e.kind == events::Kind::History as u32)
            .count(),
        0,
        "an acceptance writes no history event"
    );
    // The record is the balance row.
    assert_eq!(
        chain
            .open::<_, AddressTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token && r.trustee == bob && r.beneficiary == bob && r.kind == 0)
            .count(),
        1
    );

    // A TRANSFER, proven: its UI event carries its number; a merkle event
    // is emitted; NO history event is; and its memo is in its log row,
    // under that number.
    a.mint(token, 100.into(), "".into()).get()?;
    chain.finish_block();
    chain.take_events();
    let sent = a.transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        30.into(),
        Memo::new("kept in the log".into()).unwrap(),
        vec![],
        TransferFlags(flag::PROVE),
        Terms::NONE,
    );
    let seq = sent.get()?;
    assert_ne!(seq, Seq::NONE);
    assert_eq!(merkle_events(&sent.trace), 1);
    chain.finish_block();
    let emitted = ours(&chain);
    assert_eq!(
        emitted
            .iter()
            .filter(|e| e.kind == events::Kind::History as u32)
            .count(),
        0,
        "a transfer writes no history event"
    );
    let said = told(&emitted);
    assert!(
        matches!(&said[..], [Event::Transferred { token: t, seq: n, memo, .. }] if *t == token && *n == seq.0 && memo == "kept in the log"),
        "{said:?}"
    );
    let log = LogRows::read(&chain);
    assert!(
        matches!(
            log.entries.get(&seq.0),
            Some(tokens_core::log::Entry::Transfer { memo, amount: 30, .. }) if memo == "kept in the log"
        ),
        "{:?}",
        log.entries.get(&seq.0)
    );
    // The service declares no history event at all.
    let schema = Wrapper::schema();
    let stored: Vec<String> = schema
        .history
        .keys()
        .map(|method| method.to_string())
        .collect();
    assert!(stored.is_empty(), "{stored:?}");
    Ok(())
}

// ---------------------------------------------------------------------
// WHICH SERVICE BILLS (`billingService`): the query side asks `transact`
// when the field is asked, and answers the account, or nothing.

/// What the query side answers `user` when it is asked which service
/// bills: an account, or null. Asked as a compiled query (pql, as the
/// wallet's plugin asks through its host) and as text, which must say
/// the same.
fn who_bills(chain: &Chain, user: AccountNumber) -> serde_json::Value {
    let (compiled, _) = pql_answer(chain, user, "{ billingService headBlock }");
    assert!(compiled.get("errors").is_none(), "{compiled}");
    let login = chain.login(user, Wrapper::SERVICE).unwrap();
    let text: serde_json::Value = chain
        .graphql_auth(
            Wrapper::SERVICE,
            "query { billingService headBlock }",
            &login,
        )
        .unwrap();
    assert!(text.get("errors").is_none(), "{text}");
    assert_eq!(
        compiled["data"]["billingService"], text["data"]["billingService"],
        "the compiled query and the text one say the same"
    );
    compiled["data"]["billingService"].clone()
}

/// WHERE `transact` NAMES NO BILLING SERVICE, NONE IS ANSWERED. THE TEST
/// MAKES THAT STATE ITSELF, and takes it from no package set: `transact`
/// is first told that nobody bills (the null account, by a transaction
/// the producer stages as `transact`; the tester's own set installs no
/// billing service, so on it this changes nothing), it is checked that
/// `transact` then answers the null account, and only then is the query
/// side asked: the field is null, not
/// an account without a name. The field takes no argument and is an
/// account or nothing in the schema. (The fault this catches: an account
/// answered without `transact` being asked, or the null account answered
/// as an account.)
#[psibase::test_case(packages("Tokens"))]
fn the_query_side_answers_that_nobody_bills_where_transact_names_no_service(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::transact;
    let producer = psibase::tester::PRODUCER_ACCOUNT;
    let alice = account!("alice");
    chain.new_account(alice)?;
    chain
        .propose::<transact::Wrapper>(producer, transact::SERVICE)
        .setBillingService(AccountNumber::new(0))
        .get()?;
    assert_eq!(
        transact::Wrapper::push(&chain).getBillingService().get()?,
        AccountNumber::new(0),
        "`transact` was told that nobody bills, and does not answer the null account"
    );
    assert_eq!(who_bills(&chain, alice), serde_json::Value::Null);
    let sdl = String::from_utf8_lossy(&chain.get(Wrapper::SERVICE, "/graphql")?.body).to_string();
    let squeezed: String = sdl.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        squeezed.contains("billingService: AccountNumber ")
            && !squeezed.contains("billingService: AccountNumber!"),
        "{sdl}"
    );
    Ok(())
}

/// A billing service that answers every call, as its bytes. Mirrored: the
/// stand-in `storesInItsEnd` of
/// packages/system/Transact/test/Transact-test.cpp, byte for byte (its text
/// is beside the bytes there): 212 bytes, sha256
/// ebf61d1176bedb1cc39698bdda36a55f51f5e13888f3730c5423005b0dfd4561.
const BILLING_STAND_IN: [u8; 212] = [
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x1d, 0x04, 0x60, 0x06, 0x7f, 0x7f, 0x7f,
    0x7f, 0x7f, 0x7f, 0x01, 0x7e, 0x60, 0x02, 0x7f, 0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60,
    0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x02, 0x1d, 0x02, 0x03, 0x65, 0x6e, 0x76, 0x05, 0x6b,
    0x76, 0x50, 0x75, 0x74, 0x00, 0x00, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x73, 0x65, 0x74, 0x52, 0x65,
    0x74, 0x76, 0x61, 0x6c, 0x00, 0x01, 0x03, 0x03, 0x02, 0x02, 0x03, 0x05, 0x03, 0x01, 0x00, 0x01,
    0x07, 0x23, 0x03, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x0d, 0x70, 0x73, 0x69,
    0x62, 0x61, 0x73, 0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02, 0x06, 0x63, 0x61, 0x6c,
    0x6c, 0x65, 0x64, 0x00, 0x03, 0x0a, 0x49, 0x02, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b, 0x41, 0x00,
    0x20, 0x02, 0x42, 0x80, 0x80, 0x80, 0x80, 0x80, 0xd8, 0xb1, 0xb6, 0x0a, 0x51, 0x04, 0x40, 0x41,
    0x00, 0x41, 0x10, 0x41, 0x06, 0x41, 0x80, 0x02, 0x41, 0xe4, 0x00, 0x41, 0x00, 0x10, 0x00, 0x1a,
    0x0b, 0x20, 0x02, 0x42, 0x80, 0x80, 0xf0, 0x9b, 0xe3, 0x84, 0xc6, 0xc4, 0x04, 0x51, 0x04, 0x40,
    0x41, 0x20, 0x41, 0x01, 0x10, 0x01, 0x05, 0x41, 0x84, 0x07, 0x41, 0x01, 0x10, 0x01, 0x0b, 0x0b,
    0x0b, 0x12, 0x02, 0x00, 0x41, 0x10, 0x0b, 0x06, 0x73, 0x74, 0x6f, 0x72, 0x65, 0x64, 0x00, 0x41,
    0x20, 0x0b, 0x01, 0x01,
];
// The bytes name two methods by their numbers.
const _: () = {
    assert!(psibase::method_raw!("endTransaction") == 751193765800050688);
    assert!(psibase::method_raw!("canPushTransaction") == 326819000312659968);
};

pub(crate) fn a_stand_in_bills(chain: &Chain) -> AccountNumber {
    use psibase::services::transact;
    let biller = account!("biller");
    chain.deploy_service(biller, &BILLING_STAND_IN).unwrap();
    chain
        .propose::<transact::Wrapper>(psibase::tester::PRODUCER_ACCOUNT, transact::SERVICE)
        .setBillingService(biller)
        .get()
        .unwrap();
    assert_eq!(
        transact::Wrapper::push(chain)
            .getBillingService()
            .get()
            .unwrap(),
        biller,
        "`transact` was told who bills"
    );
    biller
}

/// THE ACCOUNT `transact` NAMES IS ANSWERED, AND NO COPY OF THE SETTING
/// IS KEPT. `transact` is told that an account of this test's bills (it
/// holds the stand-in above; told by a transaction the producer stages as
/// `transact`): the field answers that account, the
/// same `transact` itself answers; and once `transact` is told that
/// nobody bills, the very next answer is none. (The fault this catches:
/// a name written into the query side, or the setting read once and
/// kept.)
#[psibase::test_case(packages("Tokens"))]
fn the_query_side_answers_the_account_transact_names_and_follows_a_change(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::transact;
    let producer = psibase::tester::PRODUCER_ACCOUNT;
    let biller = a_stand_in_bills(&chain);
    let named = transact::Wrapper::push(&chain).getBillingService().get()?;
    assert_eq!(named, biller, "`transact` was told who bills");
    assert_eq!(
        who_bills(&chain, producer),
        serde_json::json!(named.to_string())
    );
    // `transact` is told that nobody bills, by a transaction the producer
    // stages as `transact`.
    chain
        .propose::<transact::Wrapper>(producer, transact::SERVICE)
        .setBillingService(AccountNumber::new(0))
        .get()?;
    assert_eq!(
        transact::Wrapper::push(&chain).getBillingService().get()?,
        AccountNumber::new(0)
    );
    assert_eq!(who_bills(&chain, producer), serde_json::Value::Null);
    Ok(())
}
