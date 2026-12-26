pub mod crypto;
pub mod routing;
pub mod tables;
use crypto::{Context, Envelope, Hop, INVALID};
use favor_core::entry::Kind;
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

/// The key of the tie of `a` and `b` in `unit` (`Lines`' `by_pair`): the
/// lower account, the higher, the unit.
pub fn pair_key(
    unit: Unit,
    a: AccountNumber,
    b: AccountNumber,
) -> (AccountNumber, AccountNumber, Unit) {
    if a.value < b.value {
        (a, b, unit)
    } else {
        (b, a, unit)
    }
}
/// Where a tie is listed for one of its two accounts (`Line::low_class`,
/// `Line::high_class`).
pub mod class {
    /// The account's own: it set its side of the tie at least once, or
    /// took the invite that made it. Its people.
    pub const OWN: u8 = 0;
    /// Offered by somebody the account has a tie of its own with (in
    /// another unit), and not answered. Its offers.
    pub const OFFERED: u8 = 1;
    /// Offered by anybody else, and not answered. Listed only when the
    /// account asks for those.
    pub const OFFERED_BY_OTHERS: u8 = 2;
    /// Put aside by the account (`set_aside`). Listed only when the
    /// account asks for those.
    pub const ASIDE: u8 = 3;
}
/// What `set_aside` says where the tie cannot be put aside.
pub const NOT_ASIDE: &str =
    "A tie is put aside only where you extend nothing on it and nothing stands on it";
/// What `settle` and `set_aside` say where the two have no tie in the unit.
pub const NO_TIE: &str = "No relationship with this person";
/// WHAT IS IN EFFECT of the good will the other extends `from` on
/// `line`: the smaller of what the other extends and what `from` accepts
/// of it. Both acted, or it is nothing.
pub fn in_effect(line: &Line, from: AccountNumber) -> u64 {
    if from == line.low {
        line.high_limit.min(line.low_accept)
    } else {
        line.low_limit.min(line.high_accept)
    }
}
/// The room on `line` for a favor from `from` to the other of the two:
/// what is in effect of the good will the other extends `from`
/// ([`in_effect`]), with what stands in `from`'s favor. Never below
/// nothing: where more stands than is in effect now (a limit or an
/// acceptance was lowered), what stands stays and nothing is added to it.
pub fn capacity(line: &Line, from: AccountNumber) -> u64 {
    let in_favor = if from == line.low {
        line.balance as i128
    } else {
        -(line.balance as i128)
    };
    (in_effect(line, from) as i128 + in_favor).max(0) as u64
}
/// Whether nothing is on `line`: neither side extends anything and
/// nothing stands. Such a row is not kept (what a side accepts, keeps or
/// passes on is of an offer, and goes with it).
pub fn nothing_on(line: &Line) -> bool {
    line.low_limit == 0 && line.high_limit == 0 && line.balance == 0
}
/// THE CLASSES 1 AND 2 AS THEY FOLLOW FROM THE ROWS of two accounts (all
/// their ties, in every unit): what one of them was offered and has not
/// answered is "offered by somebody it has a tie with" exactly where it
/// has a tie of its own with the other among these rows, and "offered by
/// anybody else" where it has none. Its own ties and what it put aside
/// are not touched.
pub fn reclassed(rows: &mut [Line]) {
    for low in [true, false] {
        let of = |row: &Line| if low { row.low_class } else { row.high_class };
        let own = rows.iter().any(|row| of(row) == class::OWN);
        let offered = if own {
            class::OFFERED
        } else {
            class::OFFERED_BY_OTHERS
        };
        for row in rows.iter_mut() {
            if of(row) == class::OFFERED || of(row) == class::OFFERED_BY_OTHERS {
                if low {
                    row.low_class = offered;
                } else {
                    row.high_class = offered;
                }
            }
        }
    }
}
/// Whether `from` passes favors between others on over `line`.
pub fn passes_on(line: &Line, from: AccountNumber) -> bool {
    if from == line.low {
        line.low_forward
    } else {
        line.high_forward
    }
}
/// What `from` keeps of a favor it passes on over `line`, in millionths.
pub fn keeps(line: &Line, from: AccountNumber) -> u32 {
    if from == line.low {
        line.low_fee
    } else {
        line.high_fee
    }
}
/// The room on `line` for a favor PASSED ON from `from` to the other of
/// the two: [`capacity`] where `from` passes favors on, and nothing where
/// it does not. What `Lines` keeps the ties into an account by.
pub fn passed_room(line: &Line, from: AccountNumber) -> u64 {
    if passes_on(line, from) {
        capacity(line, from)
    } else {
        0
    }
}
/// `line` with the two members `Lines` keeps the ties into an account by
/// (`room_into_low`, `room_into_high`) set from its other members. EVERY
/// WRITE OF A ROW GOES THROUGH THIS: they are in the row only because a
/// key is made of a row's members, and say nothing of their own.
pub fn with_rooms(mut line: Line) -> Line {
    line.room_into_low = passed_room(&line, line.high);
    line.room_into_high = passed_room(&line, line.low);
    line
}

/// The most of an account's own ties that are read to find its neighbours
/// with room ([`routing::Ties::out_of`]).
pub const MAX_OWN_READ: usize = 256;

/// The ties as the search for a way asks for them ([`routing::Ties`]),
/// read from `Lines` in one unit: the ties into an account by the room
/// index, one tie of two accounts by its key, an account's own ties by
/// its own index. Each tie read is kept under a number (`lines`), which
/// is what a way names it by: twice the number for the direction from the
/// lower account, and one more for the direction from the higher.
pub struct Reader {
    table: Lines,
    unit: Unit,
    pub lines: Vec<Line>,
    numbers: std::collections::BTreeMap<u64, usize>,
}
impl Reader {
    pub fn new(table: Lines, unit: Unit) -> Reader {
        Reader {
            table,
            unit,
            lines: Vec::new(),
            numbers: Default::default(),
        }
    }
    /// The tie of a way's number, and the account the favor goes from.
    pub fn named(&self, number: usize) -> (&Line, AccountNumber) {
        let line = &self.lines[number / 2];
        (line, if number % 2 == 0 { line.low } else { line.high })
    }
    fn edge(&mut self, line: Line, from: AccountNumber) -> (usize, routing::Edge) {
        let to = if from == line.low {
            line.high
        } else {
            line.low
        };
        let edge = routing::Edge {
            from: from.value,
            to: to.value,
            capacity: capacity(&line, from),
            fee_ppm: keeps(&line, from),
            forwarding: passes_on(&line, from),
        };
        let direction = usize::from(from != line.low);
        let number = match self.numbers.get(&line.id) {
            Some(number) => *number,
            None => {
                self.numbers.insert(line.id, self.lines.len());
                self.lines.push(line);
                self.lines.len() - 1
            }
        };
        (number * 2 + direction, edge)
    }
}
impl routing::Ties for Reader {
    fn towards(
        &mut self,
        node: u64,
        least: u64,
        most: usize,
    ) -> Result<Vec<(usize, routing::Edge)>, &'static str> {
        let account = AccountNumber::new(node);
        // With room for at least `least`: the keys from that room up. (A
        // tie whose other side passes nothing on is kept at no room, and
        // nothing is asked for from no room up.)
        let from = (account, self.unit, least.max(1), AccountNumber::MIN);
        let to = (account, self.unit, u64::MAX, AccountNumber::MAX);
        let low = self.table.get_index_into_low();
        let high = self.table.get_index_into_high();
        // Each run from its far end: the roomiest first, and of equal room
        // the higher account first. So is what is taken from the two.
        let mut low = low.range(from..=to).rev().peekable();
        let mut high = high.range(from..=to).rev().peekable();
        let mut taken = Vec::new();
        while taken.len() < most {
            let from_low = match (low.peek(), high.peek()) {
                (None, None) => break,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (Some(a), Some(b)) => (a.room_into_low, a.high) >= (b.room_into_high, b.low),
            };
            // (In `into_low` the account is the lower of the two, and the
            // favor comes from the higher; in `into_high` the other way.)
            taken.push(if from_low {
                let line = low.next().unwrap();
                let other = line.high;
                (line, other)
            } else {
                let line = high.next().unwrap();
                let other = line.low;
                (line, other)
            });
        }
        Ok(taken
            .into_iter()
            .map(|(line, other)| self.edge(line, other))
            .collect())
    }
    fn between(
        &mut self,
        from: u64,
        to: u64,
    ) -> Result<Option<(usize, routing::Edge)>, &'static str> {
        let from = AccountNumber::new(from);
        let line =
            self.table
                .get_index_by_pair()
                .get(&pair_key(self.unit, from, AccountNumber::new(to)));
        Ok(line.map(|line| self.edge(line, from)))
    }
    fn out_of(&mut self, node: u64, least: u64, most: usize) -> Result<Vec<u64>, &'static str> {
        let account = AccountNumber::new(node);
        // Its OWN ties: there is room for a favor from an account only on
        // a tie whose side it set (what it accepts, or what stands in its
        // favor, and nothing comes to stand on a tie it did not set).
        let from = (account, class::OWN, self.unit, AccountNumber::MIN);
        let to = (account, class::OWN, self.unit, AccountNumber::MAX);
        // (The account's ties with lower accounts, then with higher: the
        // order of their numbers.)
        let high = self.table.get_index_by_high();
        let low = self.table.get_index_by_low();
        Ok(high
            .range(from..=to)
            .chain(low.range(from..=to))
            .take(MAX_OWN_READ)
            .filter(|line| capacity(line, account) >= least)
            .map(|line| {
                if account == line.low {
                    line.high.value
                } else {
                    line.low.value
                }
            })
            .take(most)
            .collect())
    }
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
    // The search is this query's alone: `pay` is given the way it found
    // and checks it tie by tie, and never searches (`validate_route`).
    let mut ties = Reader::new(Lines::with_service(Wrapper::SERVICE), unit);
    let route = routing::find_way(payer.value, payee.value, amount, &mut ties, routing::BOUNDS)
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
        .map(|(position, &(number, value))| {
            let (line, from) = ties.named(number);
            (
                from.value,
                Hop {
                    line: line.id,
                    amount: value,
                    revision: line.revision,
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

#[psibase::service(name = "favor", tables = "tables::tables")]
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
    /// The ties of two accounts, in every unit: all the rows there are of
    /// the two (one short range of `by_pair`; at most one for each unit).
    fn ties_of(a: AccountNumber, b: AccountNumber) -> Vec<Line> {
        let (low, high, _) = pair_key(Unit(0), a, b);
        Lines::read()
            .get_index_by_pair()
            .range((low, high, Unit(0))..=(low, high, Unit(u16::MAX)))
            .collect()
    }
    /// WRITES THE TIES OF TWO ACCOUNTS as they are to be from now on:
    /// `before` is what `Lines` holds of the two ([`ties_of`]), `after`
    /// the same rows with what the action changed, and a new row with
    /// the id 0. Every action that sets a side of a tie writes through
    /// this, and so does one that takes the last of what stood off a tie
    /// ([`moved`]); `invite_favor` writes its one row itself, the newcomer
    /// having no other. What it does:
    ///
    /// - a row with nothing on it is not kept ([`nothing_on`]): it is
    ///   deleted, or not made;
    /// - what one of the two was offered and has not answered is listed
    ///   as "by somebody it has a tie with" or "by anybody else" as the
    ///   rows that are kept say ([`reclassed`]);
    /// - the room each row is indexed by is set from its other members
    ///   ([`with_rooms`]);
    /// - a new row gets its id, and only a row that changed is written.
    fn store(before: &[Line], mut after: Vec<Line>) {
        after.retain(|row| !nothing_on(row));
        reclassed(&mut after);
        let table = Lines::read_write();
        for old in before {
            if !after.iter().any(|row| row.id == old.id) {
                table.remove(old);
            }
        }
        for row in after {
            let mut row = with_rooms(row);
            if row.id == 0 {
                row.id = next_id(1);
            } else if before.iter().any(|old| *old == row) {
                continue;
            }
            table.put(&row).unwrap();
        }
    }
    /// Writes one row whose balance an action changed: where something
    /// is still on it, the row alone; where nothing is any more (the last
    /// of what stood was returned on a tie nobody extends anything on),
    /// the ties of the two as [`store`] leaves them, without it.
    fn moved(line: &Line) {
        if nothing_on(line) {
            let before = ties_of(line.low, line.high);
            let after = before
                .iter()
                .filter(|row| row.id != line.id)
                .cloned()
                .collect();
            store(&before, after);
        } else {
            Lines::read_write().put(&with_rooms(line.clone())).unwrap();
        }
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
        let epoch = table
            .get_index_pk()
            .get(&0)
            .map_or(1, |r| r.epoch.checked_add(1).expect("Key epochs exhausted"));
        table
            .put(&RouteKey {
                key: 0,
                epoch,
                secret: secret.into_inner(),
            })
            .unwrap();
    }
    /// The sender's WHOLE SIDE of its tie with `peer` in `unit`: the good
    /// will it extends `peer` (`limit`), what it accepts of the good will
    /// `peer` extends it (`accept`), both in the unit's smallest steps;
    /// what it keeps of a favor it passes on; and whether it passes
    /// favors on.
    ///
    /// EACH DIRECTION OF A TIE IS AN OFFER AND AN ACCEPTANCE, AND THE
    /// SMALLER IS IN EFFECT ([`in_effect`]). What `peer` can come to
    /// stand at with the sender is the smaller of this `limit` and what
    /// `peer` accepts; what the sender can come to stand at with `peer`
    /// is the smaller of what `peer` extends and this `accept`. To accept
    /// whatever `peer` extends, now and later, `accept` is
    /// `routing::MAX_AMOUNT`. There is no acceptance for an account as a
    /// whole: each is of one person, in one unit.
    ///
    /// The first `set_line` between two accounts in a unit makes their
    /// tie and sets the SENDER'S side only. The other side is nothing
    /// until `peer` sets it with a `set_line` of its own: it extends
    /// nothing, ACCEPTS NOTHING, keeps nothing and passes nothing on. So
    /// extending somebody good will, however much, moves nothing and
    /// makes nobody a way for others: it is an offer, listed among
    /// `peer`'s offers and not among its people ([`class`]).
    ///
    /// The tie becomes the sender's own (its class is [`class::OWN`]),
    /// whatever it was for the sender before. Lowering a limit or an
    /// acceptance leaves what stands: nothing is added to it until it is
    /// under the smaller number again. Every call ends the quotes that
    /// used the tie (`revision`).
    ///
    /// A tie nothing is on is not kept: where, after this, neither side
    /// extends anything and nothing stands, the row is deleted (or not
    /// made), and with it what either side accepted, kept and passed on.
    /// An acceptance is of an offer; it does not wait for one.
    #[action]
    fn set_line(
        peer: AccountNumber,
        unit: Unit,
        limit: u64,
        accept: u64,
        fee_ppm: u32,
        forwarding: bool,
    ) {
        self::peer(peer);
        check_unit(unit);
        assert!(
            fee_ppm <= routing::PPM as u32,
            "Routing fee cannot exceed 100%"
        );
        let (limit, accept) = (quantity(limit), quantity(accept));
        let sender = get_sender();
        // The sender sets its side: where it had put this tie aside, it
        // takes it up again (`Asides`).
        let asides = Asides::read_write();
        if let Some(mark) = asides.get_index_pk().get(&(sender, peer, unit)) {
            asides.remove(&mark);
        }
        let before = ties_of(sender, peer);
        let mut after = before.clone();
        if !after.iter().any(|row| row.unit == unit) {
            let key = pair_key(unit, sender, peer);
            // The other's side of a new row: an offer (by whom, `store`
            // says), or PUT ASIDE where the other put aside what the
            // sender extended it in this unit before and has not taken it
            // up. What was put aside stays aside though its row went.
            let others = if asides.get_index_pk().get(&(peer, sender, unit)).is_some() {
                class::ASIDE
            } else {
                class::OFFERED_BY_OTHERS
            };
            after.push(Line {
                // (Its id is given where it is written, if it is kept.)
                id: 0,
                unit,
                low: key.0,
                high: key.1,
                low_limit: 0,
                high_limit: 0,
                low_accept: 0,
                high_accept: 0,
                balance: 0,
                low_fee: 0,
                high_fee: 0,
                // Each side is its own account's to set: the sender's is
                // set below, the other's is not set by this.
                low_forward: false,
                high_forward: false,
                // (The sender's own is set below.)
                low_class: others,
                high_class: others,
                room_into_low: 0,
                room_into_high: 0,
                revision: 0,
            });
        }
        let line = after.iter_mut().find(|row| row.unit == unit).unwrap();
        if sender == line.low {
            line.low_limit = limit;
            line.low_accept = accept;
            line.low_fee = fee_ppm;
            line.low_forward = forwarding;
            line.low_class = class::OWN;
        } else {
            line.high_limit = limit;
            line.high_accept = accept;
            line.high_fee = fee_ppm;
            line.high_forward = forwarding;
            line.high_class = class::OWN;
        }
        line.revision = line.revision.checked_add(1).expect("Revisions exhausted");
        store(&before, after);
    }
    /// THE SENDER PUTS ITS TIE WITH `peer` IN `unit` ASIDE: off its
    /// people and off its offers, into a list it sees only when it asks
    /// for what it put aside ([`class::ASIDE`]). Allowed where the sender
    /// extends nothing on the tie and nothing stands on it
    /// ([`NOT_ASIDE`]); what the sender accepts becomes nothing.
    ///
    /// NOTHING ELSE CHANGES, AND `peer` IS TOLD NOTHING BY IT. What
    /// `peer` extends stays as it is, and `peer` reads of the tie what it
    /// read of an offer nobody had answered: that nothing of it is
    /// accepted. Whether the sender never looked, looked and left it, or
    /// put it aside is not `peer`'s to know. (Where `peer` extends
    /// nothing either, nothing is on the tie and the row is deleted, as
    /// it is after any other action.)
    ///
    /// WHAT WAS PUT ASIDE STAYS ASIDE until the sender takes it up again
    /// with a `set_line` of its own for the tie. That it was put aside is
    /// kept in a row of the sender's own (`Asides`) beside the tie's, so
    /// it outlasts the tie's row: where `peer` ends what it extends (the
    /// tie's row goes, nothing being on it) and extends it again, the new
    /// row is put aside for the sender from the start, as it is where
    /// `peer` only raises or lowers what it extends. Somebody whose good
    /// will was put aside cannot bring it back among the sender's offers.
    #[action]
    fn set_aside(peer: AccountNumber, unit: Unit) {
        self::peer(peer);
        check_unit(unit);
        let sender = get_sender();
        let before = ties_of(sender, peer);
        let mut after = before.clone();
        let line = after
            .iter_mut()
            .find(|row| row.unit == unit)
            .unwrap_or_else(|| abort_message(NO_TIE));
        let extends = if sender == line.low {
            line.low_limit
        } else {
            line.high_limit
        };
        assert!(extends == 0 && line.balance == 0, "{}", NOT_ASIDE);
        if sender == line.low {
            line.low_accept = 0;
            line.low_class = class::ASIDE;
        } else {
            line.high_accept = 0;
            line.high_class = class::ASIDE;
        }
        line.revision = line.revision.checked_add(1).expect("Revisions exhausted");
        store(&before, after);
        Asides::read_write()
            .put(&Aside {
                owner: sender,
                peer,
                unit,
            })
            .unwrap();
    }
    #[action]
    fn set_receiving(request_only: bool) {
        Preferences::read_write()
            .put(&Preference {
                user: get_sender(),
                request_only,
            })
            .unwrap();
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
            moved(&t.line);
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
            // Every row there could be that names it: its own ties and
            // what it was offered, of every class, in every unit.
            let min = (newcomer, 0u8, Unit(0), AccountNumber::MIN);
            let max = (newcomer, u8::MAX, Unit(u16::MAX), AccountNumber::MAX);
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
        let inviter_is_low = inviter == key.0;
        Lines::read_write()
            .put(&with_rooms(Line {
                id: next_id(1),
                unit,
                low: key.0,
                high: key.1,
                low_limit: if inviter_is_low { amount } else { 0 },
                high_limit: if inviter_is_low { 0 } else { amount },
                // TAKING THE INVITE IS THE ACCEPTANCE: the newcomer
                // accepts what the inviter extends it, all of it. (The
                // inviter is extended nothing, and accepts nothing.)
                low_accept: if inviter_is_low { 0 } else { amount },
                high_accept: if inviter_is_low { amount } else { 0 },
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
                // The tie is the own tie of both: the inviter made the
                // invite, the newcomer took it.
                low_class: class::OWN,
                high_class: class::OWN,
                room_into_low: 0,
                room_into_high: 0,
                revision: 1,
            }))
            .unwrap();
        let time = now();
        for (owner, kind) in [
            (newcomer, Kind::InviteShownToYou),
            (inviter, Kind::InviteShownByYou),
        ] {
            Receipts::read_write()
                .put(&Receipt {
                    owner,
                    id: next_entry(owner),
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
            .unwrap_or_else(|| abort_message(NO_TIE));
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
        moved(&line);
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

// These tests execute the deployed WASM, not the Rust action implementations.
// test/contract.sh builds the artifacts before compiling this test module.
#[cfg(all(test, target_family = "wasm"))]
mod contract_tests;

// A gift invite from end to end, with the invite service (C++), billing and
// keys. It needs a psitest whose `InviteService` package is built from this
// tree (`giftInvite`), and the pql service of `Invite/query-service`.
#[cfg(all(test, target_family = "wasm"))]
mod invite_tests;
