pub mod crypto;
pub mod routing;
pub mod tables;
use crypto::{Context, Envelope, Hop, INVALID};
use favor_core::entry::Kind;
use favor_core::ui::FavorUi;
pub use favor_core::Unit;
use psibase::{AccountNumber, ServiceWrapper, Table};
pub use tables::tables::*;

/// The invite service: the one sender of `invite_favor`.
pub const INVITE_SERVICE: AccountNumber = psibase::account!("invite");
/// The unit an invite's favor is recorded in: the network's token, by
/// name. (A unit here is what two people count in, tied to no token.)
///
/// `invite_favor`'s amount is in this unit's smallest steps, as every
/// amount is: `PSI` has the token's own 4 places, so 200 PSI is
/// 2,000,000. This service scales nothing: what it is given is what it
/// records. (The scaling is the invite service's: its `favorDecimals` is
/// the places of this unit, so it passes a token of 4 places as it is,
/// scales one of fewer places up to them exactly, and makes no gift invite
/// in a token of more.)
pub const INVITE_UNIT: Unit = favor_core::PSI;

pub fn pair_key(
    unit: Unit,
    a: AccountNumber,
    b: AccountNumber,
) -> (Unit, AccountNumber, AccountNumber) {
    if a.value < b.value {
        (unit, a, b)
    } else {
        (unit, b, a)
    }
}
/// The tie WHOLE, as the event that tells its two of it: `by` is the one
/// whose side was just set (or the inviter), the other is `to`.
pub fn extended(line: &Line, by: AccountNumber) -> FavorUi {
    let low = by == line.low;
    fn pick<T>(low: bool, a: T, b: T) -> (T, T) {
        if low {
            (a, b)
        } else {
            (b, a)
        }
    }
    let (by_limit, to_limit) = pick(low, line.low_limit, line.high_limit);
    let (by_fee_ppm, to_fee_ppm) = pick(low, line.low_fee, line.high_fee);
    let (by_forwarding, to_forwarding) = pick(low, line.low_forward, line.high_forward);
    FavorUi::Extended {
        by,
        to: if low { line.high } else { line.low },
        unit: line.unit,
        by_limit,
        by_fee_ppm,
        by_forwarding,
        to_limit,
        to_fee_ppm,
        to_forwarding,
        // (`Line::balance` is in low's favor when positive.)
        balance: if low {
            line.balance
        } else {
            line.balance.checked_neg().expect("Balance overflow")
        },
    }
}
pub fn capacity(line: &Line, from: AccountNumber) -> u64 {
    let value = if from == line.low {
        line.high_limit as i128 + line.balance as i128
    } else {
        line.low_limit as i128 - line.balance as i128
    };
    value.max(0) as u64
}
pub fn now() -> i64 {
    psibase::seconds_of(
        psibase::services::transact::Wrapper::call()
            .currentBlock()
            .time,
    )
    .ticks()
}
pub fn route_key() -> Result<RouteKey, &'static str> {
    RouteKeys::with_service(Wrapper::SERVICE)
        .get_index_pk()
        .get(&0)
        .ok_or(INVALID)
}
pub fn request_only(user: AccountNumber) -> bool {
    Preferences::with_service(Wrapper::SERVICE)
        .get_index_pk()
        .get(&user)
        .is_some_and(|p| p.request_only)
}
/// The request of `payee`'s that a favor is to be recorded against, if
/// one is named: `payee`'s own row under that name, and no other
/// account's. A name `payee` has no request under opens nothing (it was
/// never made, or it was used or withdrawn: the row is deleted then), and
/// neither does one that has run out or whose terms are not these.
pub fn check_request(
    hash: Option<&[u8; crypto::HASH]>,
    payee: AccountNumber,
    payer: AccountNumber,
    unit: Unit,
    amount: u64,
    time: i64,
) -> Result<Option<Request>, &'static str> {
    let Some(hash) = hash else {
        return if request_only(payee) {
            Err(INVALID)
        } else {
            Ok(None)
        };
    };
    let r = Requests::with_service(Wrapper::SERVICE)
        .get_index_pk()
        .get(&(payee, *hash))
        .ok_or(INVALID)?;
    if r.unit != unit
        || r.expires_at < time
        || (r.amount != 0 && r.amount != amount)
        || r.payer.is_some_and(|p| p != payer)
    {
        return Err(INVALID);
    }
    Ok(Some(r))
}
/// Authenticated query entry point. All details remain local to the query;
/// only the sealed route and public payment summary are returned to the signer.
///
/// `amount` is in the unit's smallest steps. What comes back is the public
/// summary and the envelope's bytes ([`crypto::ENVELOPE`] of them).
pub fn quote(
    payer: AccountNumber,
    payee: AccountNumber,
    unit: Unit,
    amount: u64,
    reference: &Reference,
    request_secret: Option<&[u8; crypto::HASH]>,
    random: &[u8; crypto::RANDOM],
) -> Result<(Context, Vec<u8>), &'static str> {
    if !favor_core::known(unit) {
        return Err(favor_core::UNKNOWN);
    }
    let time = now();
    let request = request_secret.map(crypto::secret_hash);
    let invoice = check_request(request.as_ref(), payee, payer, unit, amount, time)?;
    let key = route_key()?;
    let mut lines = Vec::<Line>::new();
    let mut indexes = std::collections::BTreeMap::<u64, usize>::new();
    let route = routing::find_route_with(payer.value, payee.value, amount, |node| {
        let account = AccountNumber::new(node);
        let table = Lines::with_service(Wrapper::SERVICE);
        let low = table.get_index_by_low();
        let high = table.get_index_by_high();
        let min = (account, unit, AccountNumber::MIN);
        let max = (account, unit, AccountNumber::MAX);
        let mut incoming = vec![];
        for line in low
            .range(min..=max)
            .chain(high.range(min..=max))
            .take(routing::MAX_EDGES + 1)
        {
            if incoming.len() >= routing::MAX_EDGES {
                return Err(INVALID);
            }
            let index = if let Some(&index) = indexes.get(&line.id) {
                index
            } else {
                if lines.len() >= routing::MAX_EDGES {
                    return Err(INVALID);
                }
                let index = lines.len();
                indexes.insert(line.id, index);
                lines.push(line.clone());
                index
            };
            let from_low = account == line.high;
            let from = if from_low { line.low } else { line.high };
            incoming.push((
                index * 2 + usize::from(!from_low),
                routing::Edge {
                    from: from.value,
                    to: node,
                    capacity: capacity(&line, from),
                    fee_ppm: if from_low {
                        line.low_fee
                    } else {
                        line.high_fee
                    },
                    forwarding: if from_low {
                        line.low_forward
                    } else {
                        line.high_forward
                    },
                },
            ));
        }
        Ok(incoming)
    })
    .map_err(|_| INVALID)?;
    let context = Context {
        epoch: key.epoch,
        payer: payer.value,
        payee: payee.value,
        unit: unit.0,
        amount,
        total: route.total,
        expires_at: invoice
            .as_ref()
            .map_or(time + 60, |r| r.expires_at.min(time + 60)),
        reference: *reference,
        request,
    };
    let hops: Vec<_> = route
        .transfers
        .iter()
        .enumerate()
        .map(|(position, &(index, value))| {
            let l = &lines[index / 2];
            (
                (if index % 2 == 0 { l.low } else { l.high }).value,
                Hop {
                    line: l.id,
                    amount: value,
                    revision: l.revision,
                    end: position + 1 == route.transfers.len(),
                },
            )
        })
        .collect();
    let encoded = Envelope::seal(&key.secret, context.clone(), &hops, random)?;
    Ok((context, encoded))
}
#[derive(Debug)]
pub struct Transfer {
    pub line: Line,
    pub from: AccountNumber,
    pub to: AccountNumber,
    pub amount: u64,
}
/// Validates at most seven rows. Never loads the graph or invokes route search.
/// The same helper is used by execution and native security tests.
pub fn validate_route(
    envelope: &Envelope,
    secret: &[u8],
    mut load: impl FnMut(u64) -> Option<Line>,
) -> Result<Vec<Transfer>, &'static str> {
    envelope.authenticate(secret)?;
    let c = &envelope.context;
    let (payer, payee) = (AccountNumber::new(c.payer), AccountNumber::new(c.payee));
    if payer == payee || c.amount == 0 || c.total < c.amount || c.total > routing::MAX_AMOUNT {
        return Err(INVALID);
    }
    let mut current = payer;
    let mut expected = c.total;
    let mut seen = vec![payer];
    let mut result = Vec::new();
    for index in 0..crypto::SLOTS {
        let hop = envelope.open(secret, current.value, index)?;
        let line = load(hop.line).ok_or(INVALID)?;
        if line.unit.0 != c.unit
            || line.revision != hop.revision
            || !(current == line.low || current == line.high)
            || hop.amount == 0
            || hop.amount > routing::MAX_AMOUNT
            || hop.amount > capacity(&line, current)
        {
            return Err(INVALID);
        }
        let low = current == line.low;
        let next = if low { line.high } else { line.low };
        if seen.contains(&next) {
            return Err(INVALID);
        }
        let fee = if index == 0 {
            0
        } else {
            if !(if low {
                line.low_forward
            } else {
                line.high_forward
            }) {
                return Err(INVALID);
            }
            let ppm = if low { line.low_fee } else { line.high_fee };
            if ppm > routing::PPM as u32 {
                return Err(INVALID);
            }
            ((hop.amount as u128 * ppm as u128 + routing::PPM as u128 - 1) / routing::PPM as u128)
                as u64
        };
        if hop.amount.checked_add(fee) != Some(expected) {
            return Err(INVALID);
        }
        result.push(Transfer {
            line,
            from: current,
            to: next,
            amount: hop.amount,
        });
        if hop.end {
            if next != payee || hop.amount != c.amount {
                return Err(INVALID);
            }
            return Ok(result);
        }
        if next == payee {
            return Err(INVALID);
        }
        current = next;
        expected = hop.amount;
        seen.push(next);
    }
    Err(INVALID)
}
/// The bounds of what an action is given, declared in its signature: a
/// longer string or list is refused where the arguments are read, before
/// the action runs.
pub const MAX_MEMO: usize = 256;
/// A reference: 16 bytes, which the sender's client plugin makes from its
/// host's randomness. It is what makes a record ONE record: `pay` and
/// `settle` keep each one a sender has used (`Payments`), and a second use
/// by the same sender is refused, so nothing is recorded twice. Any 16
/// bytes are a reference; nothing reads one from text.
pub type Reference = [u8; crypto::REFERENCE];
/// A note for the two a favor is between.
pub type Note = psio::pssz::BoundedString<MAX_MEMO>;
/// A request's name: the SHA-256 of its secret, as its 32 bytes. Any 32
/// bytes are a name; nothing reads one from text.
pub type RequestName = [u8; crypto::HASH];
/// A sealed way: an envelope's bytes ([`crypto::ENVELOPE`] of them).
pub type Sealed = psio::pssz::BoundedBytes<{ crypto::ENVELOPE }>;
/// The key quotes are sealed with: 32 bytes.
pub type RouteSecret = psio::pssz::BoundedBytes<32>;

#[psibase::service(
    name = "favor",
    tables = "tables::tables",
    ui_events = "favor_core::ui::FavorUi"
)]
pub mod service {
    use super::*;
    use psibase::*;
    fn peer(peer: AccountNumber) {
        assert_ne!(peer, get_sender(), "Choose someone other than yourself");
        assert!(
            services::accounts::Wrapper::call().exists(peer),
            "Account does not exist"
        );
    }
    /// An amount an action was given: a whole number of the unit's
    /// smallest steps, at most `routing::MAX_AMOUNT`.
    fn quantity(value: u64) -> u64 {
        assert!(value <= routing::MAX_AMOUNT, "{}", routing::TOO_LARGE);
        value
    }
    /// A unit an action was given: one of the built-in units.
    fn check_unit(unit: Unit) {
        assert!(favor_core::known(unit), "{}", favor_core::UNKNOWN);
    }
    fn next_id(key: u8) -> u64 {
        let table = Counters::read_write();
        let id = table.get_index_pk().get(&key).map_or(1, |r| r.next);
        table
            .put(&Counter {
                key,
                next: id.checked_add(1).expect("IDs exhausted"),
            })
            .unwrap();
        id
    }
    /// The number of `owner`'s next receipt: 1, 2, 3 in the order its
    /// receipts are written, with no gap. It is kept in a row of the
    /// owner's own (`Sequences`) and is NOT worked out from `Receipts`: no
    /// action reads that table.
    fn next_entry(owner: AccountNumber) -> u64 {
        let table = Sequences::read_write();
        let id = table.get_index_pk().get(&owner).map_or(1, |row| row.next);
        table
            .put(&Sequence {
                owner,
                next: id.checked_add(1).expect("IDs exhausted"),
            })
            .unwrap();
        id
    }
    /// A reference is used once by a sender: `pay` and `settle` share
    /// the sender's references, and the second use of one is refused.
    /// This is the one read of `Payments`: the sender's row for this
    /// reference, on every `pay` and `settle`.
    fn check_nonce(nonce: &Reference) {
        assert!(
            Payments::read()
                .get_index_pk()
                .get(&(get_sender(), *nonce))
                .is_none(),
            "This payment reference has already been used"
        );
    }
    /// Network administrator provisions a random 256-bit key in protected
    /// objective state. Rotation invalidates all previews; no keys are in WASM.
    #[action]
    fn rotate_key(secret: RouteSecret) {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Only the service owner can rotate routing keys"
        );
        assert_eq!(secret.len(), 32, "A 256-bit routing key is required");
        let table = RouteKeys::read_write();
        let before = table.get_index_pk().get(&0);
        let first = before.is_none();
        let epoch = before.map_or(1, |r| r.epoch.checked_add(1).expect("Key epochs exhausted"));
        table
            .put(&RouteKey {
                key: 0,
                epoch,
                secret: secret.into_inner(),
            })
            .unwrap();
        // TOLD: everybody, ONCE in a chain's life. From the first key on
        // quotes can be sealed (`settings.routing_ready`); a later key
        // changes nothing anybody is shown, and says nothing.
        if first {
            FavorUi::Ready {}.emit_public();
        }
    }
    /// The sender's side of its tie with `peer` in `unit`: the good will it
    /// extends (`limit`, in the unit's smallest steps), what it keeps of a
    /// favor it passes on, and whether it passes favors on.
    ///
    /// The first `set_line` between two accounts makes their tie, and sets
    /// the sender's side of it ONLY. The other side starts as nothing:
    /// it extends nothing, keeps nothing and PASSES NOTHING ON, until
    /// `peer` sets it with a `set_line` of its own. So nobody passes a
    /// favor on over a tie they have not set their own side of: extending
    /// somebody a large limit does not make them a way for others.
    #[action]
    fn set_line(peer: AccountNumber, unit: Unit, limit: u64, fee_ppm: u32, forwarding: bool) {
        self::peer(peer);
        check_unit(unit);
        assert!(
            fee_ppm <= routing::PPM as u32,
            "Routing fee cannot exceed 100%"
        );
        let limit = quantity(limit);
        let sender = get_sender();
        let key = pair_key(unit, sender, peer);
        let mut line = Lines::read()
            .get_index_by_pair()
            .get(&key)
            .unwrap_or_else(|| Line {
                id: next_id(1),
                unit,
                low: key.1,
                high: key.2,
                low_limit: 0,
                high_limit: 0,
                balance: 0,
                low_fee: 0,
                high_fee: 0,
                // Each side is its own account's to set: the sender's is
                // set below, the other's is not set by this.
                low_forward: false,
                high_forward: false,
                revision: 0,
            });
        if sender == line.low {
            line.low_limit = limit;
            line.low_fee = fee_ppm;
            line.low_forward = forwarding;
        } else {
            line.high_limit = limit;
            line.high_fee = fee_ppm;
            line.high_forward = forwarding;
        }
        line.revision = line.revision.checked_add(1).expect("Revisions exhausted");
        Lines::read_write().put(&line).unwrap();
        // TOLD: the two of the tie, the tie whole. Both see both sides.
        extended(&line, sender).emit(&[sender, peer]);
    }
    #[action]
    fn set_receiving(request_only: bool) {
        let account = get_sender();
        Preferences::read_write()
            .put(&Preference {
                user: account,
                request_only,
            })
            .unwrap();
        // TOLD: the sender alone.
        FavorUi::Receiving {
            account,
            request_only,
        }
        .emit(&[account]);
    }
    /// `hash`: the request's name, the SHA-256 of a secret its maker
    /// keeps (32 bytes). `amount` in the unit's smallest steps; 0: any amount.
    ///
    /// The request is the sender's, kept under (sender, name): it is
    /// refused only where the SENDER has a request under that name
    /// already. What another account made under the same name is that
    /// account's, and is not looked at.
    #[action]
    fn create_request(
        hash: RequestName,
        unit: Unit,
        amount: u64,
        expires_at: i64,
        payer: Option<AccountNumber>,
    ) {
        check_unit(unit);
        let amount = quantity(amount);
        assert!(
            expires_at > now() && expires_at <= now() + 30 * 86400,
            "Choose an expiry within 30 days"
        );
        if let Some(p) = payer {
            peer(p);
        }
        let owner = get_sender();
        let table = Requests::read_write();
        assert!(
            table.get_index_pk().get(&(owner, hash)).is_none(),
            "Payment request already exists"
        );
        table
            .put(&Request {
                owner,
                hash,
                unit,
                amount,
                expires_at,
                payer,
            })
            .unwrap();
        // TOLD: the sender alone. (A request's secret is handed on by the
        // one who made it, outside this service.)
        FavorUi::Asked {
            account: owner,
            request: hash,
            unit,
            amount,
            expires_at,
            payer,
        }
        .emit(&[owner]);
    }
    /// The sender withdraws its own request of this name: the row is
    /// deleted. One the sender does not have (never made, used, or
    /// withdrawn already) is refused with "Payment request not found". A
    /// request that ran out stays until its owner withdraws it so.
    #[action]
    fn revoke_request(hash: RequestName) {
        let table = Requests::read_write();
        let r = table
            .get_index_pk()
            .get(&(get_sender(), hash))
            .expect("Payment request not found");
        table.remove(&r);
        // TOLD: the sender alone, by the request's name as it was stored.
        FavorUi::Withdrawn {
            account: r.owner,
            request: r.hash,
        }
        .emit(&[r.owner]);
    }
    /// The complete encoded route is an action argument. Objective execution
    /// authenticates and checks only its rows; search is subjective query work.
    ///
    /// `amount` and `max_total` are in the unit's smallest steps;
    /// `encoded_route` is the envelope a quote gave, as its bytes;
    /// `reference` is the 16 bytes the quote was asked for under. A
    /// reference the sender has used before, in `pay` or in `settle`, is
    /// refused ("This payment reference has already been used"): the
    /// same record is not made twice.
    ///
    /// Everybody on the way gets a receipt, each numbered as its owner's
    /// own next. What comes back is the number of the SENDER's.
    #[action]
    fn pay(
        payee: AccountNumber,
        unit: Unit,
        amount: u64,
        max_total: u64,
        encoded_route: Sealed,
        reference: Reference,
        memo: Note,
    ) -> u64 {
        let memo = memo.into_inner();
        check_unit(unit);
        check_nonce(&reference);
        let e = Envelope::parse(encoded_route.inner()).unwrap_or_else(|e| abort_message(e));
        let c = &e.context;
        let time = now();
        let sender = get_sender();
        let key = route_key().unwrap_or_else(|e| abort_message(e));
        assert!(
            c.epoch == key.epoch
                && c.payer == sender.value
                && c.payee == payee.value
                && c.unit == unit.0
                && c.amount == amount
                && c.total <= max_total
                && c.reference == reference
                && c.expires_at >= time
                && c.expires_at <= time + 300,
            "{}",
            INVALID
        );
        let invoice = check_request(c.request.as_ref(), payee, sender, unit, c.amount, time)
            .unwrap_or_else(|e| abort_message(e));
        let mut transfers =
            validate_route(&e, &key.secret, |id| Lines::read().get_index_pk().get(&id))
                .unwrap_or_else(|e| abort_message(e));
        for t in &mut transfers {
            let delta = t.amount as i64;
            t.line.balance = if t.from == t.line.low {
                t.line.balance.checked_sub(delta)
            } else {
                t.line.balance.checked_add(delta)
            }
            .expect("Balance overflow");
            Lines::read_write().put(&t.line).unwrap();
        }
        // The sender's own receipt's number: what the action gives back.
        let mut mine = 0;
        for pos in 0..=transfers.len() {
            let incoming = pos.checked_sub(1).map(|i| &transfers[i]);
            let outgoing = transfers.get(pos);
            let owner = outgoing.map_or_else(|| incoming.unwrap().to, |t| t.from);
            let id = next_entry(owner);
            if owner == sender {
                mine = id;
            }
            Receipts::read_write()
                .put(&Receipt {
                    owner,
                    id,
                    kind: if owner == sender {
                        Kind::ShownToYou
                    } else if owner == payee {
                        Kind::ShownByYou
                    } else {
                        Kind::PassedOn
                    }
                    .number(),
                    unit,
                    incoming: if owner == payee {
                        Some(sender)
                    } else {
                        incoming.map(|t| t.from)
                    },
                    outgoing: if owner == sender {
                        Some(payee)
                    } else {
                        outgoing.map(|t| t.to)
                    },
                    // THE ONE WHO RECORDS HAS THE FAVOR'S SIZE as what
                    // reached them (the favor did; no tie brought it:
                    // `incoming` is none), and as what went on from them
                    // what was put on their side: the favor and what
                    // those on the way keep. Everybody else has what
                    // moved on the tie it reached them by, and on the
                    // tie it went on by.
                    received: if owner == sender {
                        amount
                    } else {
                        incoming.map_or(0, |t| t.amount)
                    },
                    sent: outgoing.map_or(0, |t| t.amount),
                    memo: if owner == sender || owner == payee {
                        memo.clone()
                    } else {
                        String::new()
                    },
                    time,
                })
                .unwrap();
            // TOLD: `owner` alone, its own part and nothing else of the
            // way. One who passes the favor on is told the neighbour it
            // reached them from, the neighbour it went on to and the two
            // amounts: not who began it, who it is for, the note, or any
            // other step. Only the two ends are told the other end and the
            // note, and only the one it is for the request it used up.
            //
            // AT MOST `favor_core::ui::MAX_ACCOUNTS_ON_A_WAY` OF THESE: a
            // way has at most `crypto::SLOTS` steps (`validate_route`).
            FavorUi::Recorded {
                account: owner,
                id,
                unit,
                time,
                from: incoming.map(|t| t.from),
                // (As the receipt above: the one who records is told the
                // favor's size, which they typed themselves.)
                received: if owner == sender {
                    amount
                } else {
                    incoming.map_or(0, |t| t.amount)
                },
                to: outgoing.map(|t| t.to),
                sent: outgoing.map_or(0, |t| t.amount),
                payer: (owner == payee).then_some(sender),
                payee: (owner == sender).then_some(payee),
                note: psio::pssz::BoundedString(if owner == sender || owner == payee {
                    memo.clone()
                } else {
                    String::new()
                }),
                request: if owner == payee { c.request } else { None },
            }
            .emit(&[owner]);
        }
        // A request is used once: its row goes with the favor recorded
        // against it. What is left of it is this favor's entry.
        if let Some(r) = invoice {
            Requests::read_write().remove(&r);
        }
        Payments::read_write()
            .put(&Payment {
                payer: sender,
                nonce: reference,
            })
            .unwrap();
        mine
    }
    /// AN INVITE'S FAVOR. Only the invite service sends this, from the action
    /// in which it has just created `newcomer` for an invite that `inviter`
    /// made and paid for: `inviter` gave the new account `amount` of fuel and
    /// tokens, a favor shown, which is accounted for here and nowhere
    /// enforced.
    ///
    /// What is stored is what `inviter`'s own `set_line(newcomer, PSI,
    /// amount, 0, true)` followed by `newcomer` drawing all of it (paying
    /// `inviter` `amount`) would store: an ordinary line in `PSI` with
    /// `inviter`'s limit `amount` and the balance `amount` in `inviter`'s
    /// favor, and the two receipts of a payment, which are of kinds of their
    /// own ([`Kind::InviteShownToYou`] for `newcomer`,
    /// [`Kind::InviteShownByYou`] for `inviter`) and carry no note: an
    /// invite's favor is told by its kind and by nothing else. Nothing
    /// more: `newcomer`'s
    /// own limit stays 0 (what good will it extends `inviter` in return is
    /// its own `set_line`, when it chooses), and no route, quote or
    /// signature of `newcomer` is involved.
    ///
    /// The invite is the INVITER's act, so the inviter's side of the line
    /// passes favors on, as its own `set_line` above would have said. The
    /// newcomer's side is not set by it: it passes nothing on until the
    /// newcomer sets it (`set_line`).
    ///
    /// `amount` is in the smallest steps of `PSI` ([`INVITE_UNIT`]: the
    /// token's own 4 decimal places), and is recorded as it is given.
    ///
    /// It applies to a NEW account only. The sender is checked; and whatever
    /// the sender does, this refuses a `newcomer` that has any line here, in
    /// any unit, with anybody: nothing is ever put on the balance of
    /// an account that already has a relationship in this app. (A line is
    /// opened only with an account that exists, so a new account has none.)
    /// That `newcomer` was created in the same action is the invite
    /// service's own guarantee: it calls this once, right after `auth-sig`
    /// made the account, and nowhere else.
    #[action]
    fn invite_favor(newcomer: AccountNumber, inviter: AccountNumber, amount: u64) {
        assert_eq!(
            get_sender(),
            INVITE_SERVICE,
            "Only the invite service records an invite's favor"
        );
        assert_ne!(newcomer, inviter, "Choose someone other than yourself");
        let accounts = services::accounts::Wrapper::call();
        assert!(
            accounts.exists(newcomer) && accounts.exists(inviter),
            "Account does not exist"
        );
        assert!(
            amount > 0 && amount <= routing::MAX_AMOUNT,
            "{}",
            routing::TOO_LARGE
        );
        let table = Lines::read();
        let none = |index: bool| {
            // Every unit there could be: from the lowest code to the highest.
            let min = (newcomer, Unit(0), AccountNumber::MIN);
            let max = (newcomer, Unit(u16::MAX), AccountNumber::MAX);
            if index {
                table.get_index_by_low().range(min..=max).next().is_none()
            } else {
                table.get_index_by_high().range(min..=max).next().is_none()
            }
        };
        assert!(
            none(true) && none(false),
            "An invite's favor is recorded for a new account only"
        );
        let unit = INVITE_UNIT;
        let key = pair_key(unit, inviter, newcomer);
        let inviter_is_low = inviter == key.1;
        let line = Line {
            id: next_id(1),
            unit,
            low: key.1,
            high: key.2,
            low_limit: if inviter_is_low { amount } else { 0 },
            high_limit: if inviter_is_low { 0 } else { amount },
            // (The sign of `Line::balance`: positive is in low's favor.)
            balance: if inviter_is_low {
                amount as i64
            } else {
                -(amount as i64)
            },
            low_fee: 0,
            high_fee: 0,
            // The inviter's side passes favors on; the newcomer's,
            // which the newcomer has not set, does not.
            low_forward: inviter_is_low,
            high_forward: !inviter_is_low,
            revision: 1,
        };
        Lines::read_write().put(&line).unwrap();
        // TOLD: the two of the new tie, the tie whole as the invite leaves
        // it (the inviter's good will, and all of it standing in the
        // inviter's favor).
        extended(&line, inviter).emit(&[inviter, newcomer]);
        let time = now();
        for (owner, kind) in [
            (newcomer, Kind::InviteShownToYou),
            (inviter, Kind::InviteShownByYou),
        ] {
            let id = next_entry(owner);
            Receipts::read_write()
                .put(&Receipt {
                    owner,
                    id,
                    kind: kind.number(),
                    unit,
                    incoming: (owner == inviter).then_some(newcomer),
                    outgoing: (owner == newcomer).then_some(inviter),
                    // As `pay` writes the two: the one the favor was
                    // shown to (the newcomer) has its size as what
                    // reached it and, as what went on, what was put on
                    // its side: here the same, nobody is in between.
                    received: amount,
                    sent: if owner == newcomer { amount } else { 0 },
                    memo: String::new(),
                    time,
                })
                .unwrap();
            // TOLD: `owner` alone, the entry of its own history under its
            // own number: one event for each of the two, since each
            // numbers its entries for itself. It moves nothing: the tie
            // above already stands as the invite left it.
            FavorUi::Invited {
                account: owner,
                id,
                unit,
                time,
                newcomer,
                inviter,
                amount,
            }
            .emit(&[owner]);
        }
    }
    /// A FAVOR RETURNED, recorded by the one it was returned to: the sender
    /// says that `peer` returned `amount` of the favors the sender has shown
    /// it (outside this app: a meal, a ride, a hand). The balance in the
    /// sender's favor goes down by `amount` (in the unit's smallest steps);
    /// it cannot go below zero. No route and no fee. `nonce`: the reference
    /// (16 bytes) it is recorded under; one the sender has used before, in
    /// `pay` or here, is refused, as in `pay`. What comes back is the
    /// number of the sender's own receipt of it.
    #[action]
    fn settle(peer: AccountNumber, unit: Unit, amount: u64, nonce: Reference) -> u64 {
        self::peer(peer);
        check_unit(unit);
        check_nonce(&nonce);
        let sender = get_sender();
        let mut line = Lines::read()
            .get_index_by_pair()
            .get(&pair_key(unit, sender, peer))
            .expect("No relationship with this person");
        let amount = quantity(amount);
        let shown = if sender == line.low {
            line.balance as i128
        } else {
            -(line.balance as i128)
        };
        assert!(
            amount > 0 && amount as i128 <= shown,
            "A favor returned cannot be more than the favors you have shown this person"
        );
        if sender == line.low {
            line.balance -= amount as i64;
        } else {
            line.balance += amount as i64;
        }
        Lines::read_write().put(&line).unwrap();
        let time = now();
        let mut mine = 0;
        for (owner, other, kind) in [
            (sender, peer, Kind::ReturnRecorded),
            (peer, sender, Kind::Returned),
        ] {
            let id = next_entry(owner);
            if owner == sender {
                mine = id;
            }
            Receipts::read_write()
                .put(&Receipt {
                    owner,
                    id,
                    kind: kind.number(),
                    unit,
                    incoming: Some(other),
                    outgoing: None,
                    received: amount,
                    sent: 0,
                    memo: String::new(),
                    time,
                })
                .unwrap();
            // TOLD: `owner` alone, under its own entry's number: one
            // event for each of the two of the tie, since each numbers
            // its entries for itself. What the sender has shown `peer` is
            // `amount` less.
            FavorUi::Returned {
                account: owner,
                id,
                unit,
                time,
                by: peer,
                to: sender,
                amount,
            }
            .emit(&[owner]);
        }
        Payments::read_write()
            .put(&Payment {
                payer: sender,
                nonce,
            })
            .unwrap();
        mine
    }
}
#[cfg(test)]
mod tests;

// The client plugin's query text and its reading of the answers, compiled
// from its source, so that a chain test sends exactly what the plugin
// sends and reads the answer as the plugin reads it.
#[cfg(all(test, target_family = "wasm"))]
use favor_client_api as api;
#[cfg(all(test, target_family = "wasm"))]
#[allow(dead_code)]
#[path = "../../client-plugin/src/answers.rs"]
mod answers;

// What the client plugin holds and how it folds this service's events,
// compiled from its source too: a chain test holds what it makes of the
// events the service really emits to what the query service answers.
// (That file names this crate as the plugin does.)
#[cfg(all(test, target_family = "wasm"))]
extern crate self as favor;
#[cfg(all(test, target_family = "wasm"))]
#[allow(dead_code)]
#[path = "../../client-plugin/src/held.rs"]
mod held;

// These tests execute the deployed WASM, not the Rust action implementations.
// test/contract.sh builds the artifacts before compiling this test module.
#[cfg(all(test, target_family = "wasm"))]
mod contract_tests;

// A gift invite from end to end, with the invite service (C++), billing and
// keys. It needs a psitest whose `InviteService` package is built from this
// tree (`giftInvite`), and the pql service of `Invite/query-service`.
#[cfg(all(test, target_family = "wasm"))]
mod invite_tests;
