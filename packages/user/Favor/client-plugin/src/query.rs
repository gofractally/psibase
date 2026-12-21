//! The plugin's live schema (`favor_client_api::live`), answered from the
//! plugin's picture and from nothing else.
//!
//! A resolver never waits and asks nobody: the part it needs it NOTES
//! ([`Root::reads`]) and answers from what is held of it (nothing, for the
//! moment, where nothing is); whoever runs the query then has what is
//! missing read and runs it once more. The same goes for what only this
//! device keeps (the secrets of requests made here) and for what a hashed
//! account is called.
//!
//! What the person did here and the chain has not yet said is laid over
//! what is held, here, and marked (`pending`).

use crate::api::live::{self, Entry, History, NotFollowed, Request, Requests, Settings, Tie, Ties};
use crate::picture::{self, Change, Part, Reads, TieKey};
use favor_core::entry::Kind;
use psibase::AccountNumber;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

pub struct Root {
    /// The signed-in account's name; empty: nobody.
    pub user: String,
    /// The secrets this device keeps, by the request's name. None:
    /// not read yet (a resolver that needs them says so).
    pub secrets: Option<BTreeMap<picture::Name, [u8; 32]>>,
    /// What this run selected of the picture.
    pub reads: RefCell<Reads>,
    /// Whether this run needed the secrets.
    pub needs_secrets: Cell<bool>,
    /// The hashed accounts this run worded and whose names are not known.
    pub unnamed: RefCell<BTreeSet<u64>>,
    /// Whether the answer includes what the chain has not yet said.
    pub pending: Cell<bool>,
    /// What this run selects of the picture could not be had (the words
    /// of the failure): every field that selects of it fails with them.
    pub failed: Option<String>,
}

impl Root {
    pub fn new(user: String, secrets: Option<BTreeMap<picture::Name, [u8; 32]>>) -> Root {
        Root {
            user,
            secrets,
            reads: RefCell::default(),
            needs_secrets: Cell::new(false),
            unnamed: RefCell::default(),
            pending: Cell::new(false),
            failed: None,
        }
    }

    /// The root of an answer that says a failure: what the query selects
    /// of the picture could not be had now, for `why`. Each field that
    /// selects of the picture fails with those words (after "nobody is
    /// signed in", which comes first), and nothing is noted as selected.
    pub fn failing(user: String, why: String) -> Root {
        Root {
            failed: Some(why),
            ..Root::new(user, None)
        }
    }

    /// Somebody is signed in; and `part` is noted as selected.
    fn selects(&self, part: Part) -> Result<(), String> {
        if picture::account(&self.user).is_none() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        if let Some(why) = &self.failed {
            return Err(why.clone());
        }
        self.reads.borrow_mut().parts.insert(part);
        Ok(())
    }

    /// What an account is called, for a view to show. A hashed account
    /// whose name is not known yet is noted, and is its number's text for
    /// the moment.
    fn word(&self, account: AccountNumber) -> String {
        picture::name(account).unwrap_or_else(|| {
            self.unnamed.borrow_mut().insert(account.value);
            account.to_string()
        })
    }

    fn worded(&self, account: Option<AccountNumber>) -> String {
        account
            .map(|account| self.word(account))
            .unwrap_or_default()
    }

    /// The ties held, with the person's own pending changes over them:
    /// each with whether it has one.
    fn ties_now(&self) -> (Vec<(TieKey, picture::Tie, bool)>, bool) {
        let (held, more) = picture::ties();
        let mut rows: Vec<(TieKey, picture::Tie, bool)> = held
            .into_iter()
            .map(|(key, tie)| (key, tie, false))
            .collect();
        for change in picture::pending(Part::Ties) {
            // (It is pending whether or not there is a row to show it in.)
            self.pending.set(true);
            let Some(key) = tie_changed(&change) else {
                continue;
            };
            // A tie that is not held is not made here: what the other
            // side of a new tie is is the service's to say.
            let Some((_, tie, pending)) = rows.iter_mut().find(|(held, ..)| *held == key) else {
                continue;
            };
            lay_over(tie, &change);
            *pending = true;
        }
        (rows, more)
    }

    /// The tie `key` that is held by itself, beyond the ties held, with
    /// the person's own pending changes over it and whether it has one.
    /// None: it is not held (yet), or the node said there is no such tie.
    fn single_now(&self, key: TieKey) -> Option<(picture::Tie, bool)> {
        let mut tie = picture::single(key)??;
        let mut pending = false;
        for change in picture::pending(Part::Ties) {
            if tie_changed(&change) == Some(key) {
                lay_over(&mut tie, &change);
                pending = true;
            }
        }
        Some((tie, pending))
    }

    /// A tie as a view is given it. The four figures are
    /// `favor_core::tie::seen`'s, as the query service's are.
    fn tie_of(&self, key: TieKey, tie: &picture::Tie, pending: bool) -> Tie {
        let seen = favor_core::tie::seen(tie.standing, tie.you_extend, tie.they_extend);
        Tie {
            peer: self.word(AccountNumber::new(key.1)),
            unit: key.0,
            shown_to_you: seen.shown_to_you,
            shown_by_you: seen.shown_by_you,
            you_extend: tie.you_extend,
            they_extend: tie.they_extend,
            can_flow_to_you: seen.can_flow_to_you,
            can_flow_to_them: seen.can_flow_to_them,
            your_fee_ppm: tie.your_fee_ppm,
            their_fee_ppm: tie.their_fee_ppm,
            your_forwarding: tie.your_forwarding,
            their_forwarding: tie.their_forwarding,
            pending,
        }
    }

    /// An entry as a view is given it. Who it is about, its size and what
    /// was kept are `favor_core::entry::told`'s, as the query service's are.
    fn entry_of(&self, entry: &picture::Entry, pending: bool) -> Entry {
        let said = favor_core::entry::told(
            entry.kind,
            entry.incoming,
            entry.outgoing,
            entry.received,
            entry.sent,
        );
        Entry {
            id: entry.id,
            kind: entry.kind.number(),
            unit: entry.unit,
            peer: self.worded(said.peer),
            amount: said.amount,
            from: self.worded(entry.incoming),
            to: self.worded(entry.outgoing),
            received: entry.received,
            sent: entry.sent,
            earned: said.earned,
            memo: entry.memo.clone(),
            time: entry.time,
            pending,
        }
    }

    /// The secret this device keeps of the request `name`, if any.
    fn secret(&self, name: &picture::Name) -> Vec<u8> {
        match &self.secrets {
            None => {
                self.needs_secrets.set(true);
                Vec::new()
            }
            Some(kept) => kept
                .get(name)
                .map(|secret| secret.to_vec())
                .unwrap_or_default(),
        }
    }
}

/// The tie a pending change of the person's own shows in, if it shows in one.
fn tie_changed(change: &Change) -> Option<TieKey> {
    match change {
        Change::Extend { peer, unit, .. } | Change::Return { peer, unit, .. } => {
            Some((*unit, peer.value))
        }
        _ => None,
    }
}

/// Lays a pending change of the person's own over the tie it shows in.
fn lay_over(tie: &mut picture::Tie, change: &Change) {
    match change {
        Change::Extend {
            amount,
            fee_ppm,
            forwarding,
            ..
        } => {
            tie.you_extend = *amount;
            tie.your_fee_ppm = *fee_ppm;
            tie.your_forwarding = *forwarding;
        }
        Change::Return { amount, .. } => {
            tie.standing = tie
                .standing
                .saturating_sub(i64::try_from(*amount).unwrap_or(i64::MAX));
        }
        _ => {}
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The people you have a tie with, by unit and then by account. It
    /// fails with `not-signed-in` if nobody is signed in.
    fn ties(&self) -> Result<Ties, String> {
        self.selects(Part::Ties)?;
        let (rows, more) = self.ties_now();
        Ok(Ties {
            rows: rows
                .iter()
                .map(|(key, tie, pending)| self.tie_of(*key, tie, *pending))
                .collect(),
            more,
        })
    }

    /// Your tie with `peer` (an account name) in `unit` (its code); null
    /// if there is none. It fails with `not-signed-in` if nobody is
    /// signed in.
    fn tie(&self, peer: String, unit: u16) -> Result<Option<Tie>, String> {
        self.selects(Part::Ties)?;
        let name = peer.trim().trim_start_matches('@');
        let Some(account) = picture::account(name) else {
            return Err(format!("{peer} is not an account's name"));
        };
        let key = (unit, account.value);
        let (rows, more) = self.ties_now();
        if let Some((key, tie, pending)) = rows.iter().find(|(held, ..)| *held == key) {
            return Ok(Some(self.tie_of(*key, tie, *pending)));
        }
        // All the account's ties are held, and this is none of them.
        if !more {
            return Ok(None);
        }
        // There are more ties than are held: this one is asked for by
        // itself. It is noted, and answered from what is held of it
        // (nothing, for the moment, where the node was not asked yet).
        self.reads
            .borrow_mut()
            .singles
            .insert(key, name.to_string());
        Ok(self
            .single_now(key)
            .map(|(tie, pending)| self.tie_of(key, &tie, pending)))
    }

    /// Your receiving setting, and whether the network is set up for
    /// recording favors. It fails with `not-signed-in` if nobody is
    /// signed in.
    fn settings(&self) -> Result<Settings, String> {
        self.selects(Part::Settings)?;
        let (mut request_only, routing_ready) = picture::settings();
        let mut pending = false;
        for change in picture::pending(Part::Settings) {
            if let Change::Receiving { request_only: set } = change {
                request_only = set;
                pending = true;
            }
        }
        if pending {
            self.pending.set(true);
        }
        Ok(Settings {
            request_only,
            routing_ready,
            pending,
        })
    }

    /// What was recorded for you, the newest first: the newest `first`
    /// entries (50 where it is not given; at most 200). It fails with
    /// `not-signed-in` if nobody is signed in.
    fn history(&self, first: Option<i32>) -> Result<History, String> {
        self.selects(Part::History)?;
        let first = first
            .map_or(live::HISTORY as usize, |first| first.max(0) as usize)
            .min(live::MAX_HISTORY);
        {
            let mut reads = self.reads.borrow_mut();
            reads.history = reads.history.max(first);
        }
        let (held, more) = picture::history(first);
        let mut rows = Vec::with_capacity(held.len() + 1);
        // A favor returned that the chain has not yet said: its number
        // and its time are the chain's to give. The newest is first.
        for change in picture::pending(Part::History).into_iter().rev() {
            if let Change::Return { peer, unit, amount } = change {
                self.pending.set(true);
                rows.push(self.entry_of(
                    &picture::Entry {
                        id: 0,
                        kind: Kind::ReturnRecorded,
                        unit,
                        incoming: Some(peer),
                        outgoing: None,
                        received: amount,
                        sent: 0,
                        memo: String::new(),
                        time: 0,
                    },
                    true,
                ));
            }
        }
        rows.extend(held.iter().map(|entry| self.entry_of(entry, false)));
        Ok(History { rows, more })
    }

    /// The requests you made that the chain lists, by name: one is
    /// listed while it can be used, and after it ran out until you
    /// withdraw it. One that was used or withdrawn is not listed. It
    /// fails with `not-signed-in` if nobody is signed in.
    fn requests(&self) -> Result<Requests, String> {
        self.selects(Part::Requests)?;
        let (held, more) = picture::requests();
        let mut rows: BTreeMap<picture::Name, (picture::Request, bool)> = held
            .into_iter()
            .map(|(name, request)| (name, (request, false)))
            .collect();
        for change in picture::pending(Part::Requests) {
            self.pending.set(true);
            match change {
                Change::Ask {
                    name,
                    unit,
                    amount,
                    expires_at,
                    from,
                } => {
                    rows.entry(name).or_insert((
                        picture::Request {
                            unit,
                            amount,
                            expires_at,
                            from,
                        },
                        true,
                    ));
                }
                // A request being withdrawn is not listed, as it will not
                // be once the chain has said so: the answer is marked
                // pending, and if the chain refuses the request is there
                // again.
                Change::Withdraw { name } => {
                    rows.remove(&name);
                }
                _ => {}
            }
        }
        Ok(Requests {
            rows: rows
                .into_iter()
                .map(|(name, (request, pending))| Request {
                    name: name.to_vec(),
                    unit: request.unit,
                    amount: request.amount,
                    expires_at: request.expires_at,
                    from: self.worded(request.from),
                    secret: self.secret(&name),
                    pending,
                })
                .collect(),
            more,
            chain_time: picture::requests_time(),
        })
    }

    /// Why what you are answered does not follow the chain by itself
    /// now: what the subscription to the service's events ended with, as
    /// the host said it. Null while the chain is followed. It is about
    /// nobody's records, and is answered signed in or not.
    fn not_followed(&self) -> Option<NotFollowed> {
        picture::not_followed().map(|why| NotFollowed {
            kind: why.kind,
            text: why.text,
        })
    }
}
