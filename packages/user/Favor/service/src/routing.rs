//! Exact integer arithmetic and a deterministic, private, backwards search
//! for a way. Deliberately independent of psibase so it can also be tested
//! with rustc --test.
//!
//! THE SEARCH READS ONLY WHAT CAN CARRY THE FAVOR. It goes from the one the
//! favor is for towards the one who records it, cheapest first, and of the
//! ties INTO an account it asks only for those with room for what still
//! has to move there and whose other side passes favors on ([`Ties::towards`]):
//! a tie below the amount is never read. So what an account's quote costs
//! does not grow with the ties that cannot carry it, and nobody's number
//! of ties refuses a quote.
//!
//! - THE PAYER'S OWN TIE FIRST. At every account reached, the payer's tie
//!   with it is looked up by key ([`Ties::between`]). The payer's own step
//!   costs nothing and accounts are reached cheapest first, so the first
//!   such tie with room ends the search with the cheapest way.
//! - AT MOST [`MAX_INTO`] TIES INTO ONE ACCOUNT ARE LISTED, the roomiest.
//!   Where that many were listed (a hub: more may have been cut off), the
//!   payer's own neighbours are looked up by key as well
//!   ([`Ties::out_of`], then [`Ties::between`]): a hub's ties are never
//!   listed whole, and a payer within two steps of it is not missed.
//! - ABOUT [`MAX_EDGES`] TIES ARE READ AT MOST. Once that many were read
//!   no further account is asked about (the last one asked about may pass
//!   it by its own list), and a way is found among what was read or not
//!   at all.
//!
//! NO ACCOUNT COMES TWICE ON A WAY, and nothing has to look for that: a
//! place is kept to go on from only if no other place at the same account
//! needs no more to arrive and has no more ties behind it. Coming back to
//! an account always needs at least as much and has more ties behind it.
//!
//! A WAY FOUND IS EXACT; IT IS THE CHEAPEST WHERE NOTHING WAS CUT. Every
//! amount and everything kept on the way is computed here as it is when the
//! favor is recorded. Past a hub whose list was cut, a cheaper way by a tie
//! with less room may exist, and a way that needs one of the ties cut off
//! (other than from the payer's own neighbour) is not found; none is ever
//! reported that cannot carry the favor.
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

/// The most one amount may be, in a unit's smallest steps (cents of `USD`,
/// satoshis of `BTC`): what one favor, one limit and one request may be,
/// and so what may stand on one side of a tie. The same number for every
/// unit: 90 trillion `USD`, 900 billion `PSI`, 90 million `BTC`.
///
/// It is below 2^53 ([`MAX_EXACT`]), so every amount a person gives and
/// every amount on record is exact as a number in a page; and a tie's
/// balance (at most this, either way) and what can flow across it (at most
/// twice this) are far inside 64 bits.
pub const MAX_AMOUNT: u64 = 9_000_000_000_000_000;
/// The largest whole number a page's number holds exactly: 2^53 - 1.
pub const MAX_EXACT: u64 = (1 << 53) - 1;
/// What an action says of an amount above [`MAX_AMOUNT`].
pub const TOO_LARGE: &str = "Amount too large";
/// The most ties of a way.
pub const MAX_HOPS: usize = 7;
/// The most places the search keeps to go on from.
pub const MAX_SEARCH: usize = 50_000;
/// After this many ties were read, listed or looked up by key, a search
/// asks about no further account.
pub const MAX_EDGES: usize = 20_000;
/// The most ties INTO one account that are listed: the roomiest.
pub const MAX_INTO: usize = 256;
/// The most of the payer's own neighbours looked up at an account whose
/// list was full.
pub const MAX_OWN: usize = 64;
pub const PPM: u64 = 1_000_000;

/// What the search says where no way was found, whatever the reason.
pub const NO_WAY: &str = "No path of good will with enough room within 7 hops";
const BAD_EDGE: &str = "Invalid routing edge";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: u64,
    pub to: u64,
    pub capacity: u64,
    /// Fee retained by `from` when it forwards a payment along this edge.
    pub fee_ppm: u32,
    pub forwarding: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Route {
    pub total: u64,
    /// Edge indexes and actual transfer amounts, ordered from payer to payee.
    pub transfers: Vec<(usize, u64)>,
}

/// Where the ties are kept, as the search asks for them. An edge comes
/// with the number its keeper knows it by (what [`Route::transfers`] names).
pub trait Ties {
    /// The ties INTO `node` that can carry `least` and whose other side
    /// passes favors on: the roomiest first, at most `most` of them.
    /// (Among ties of equal room the order is the keeper's own, the same
    /// every time.) Nothing else is read.
    fn towards(
        &mut self,
        node: u64,
        least: u64,
        most: usize,
    ) -> Result<Vec<(usize, Edge)>, &'static str>;
    /// The tie from `from` into `to`, whatever its room, if there is one.
    fn between(&mut self, from: u64, to: u64) -> Result<Option<(usize, Edge)>, &'static str>;
    /// The accounts `node` has a tie INTO with room for `least`: at most
    /// `most` of them, in the order of their numbers.
    fn out_of(&mut self, node: u64, least: u64, most: usize) -> Result<Vec<u64>, &'static str>;
}

/// The bounds of one search.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    /// [`MAX_HOPS`]: at least 1.
    pub hops: usize,
    /// [`MAX_INTO`].
    pub into: usize,
    /// [`MAX_OWN`].
    pub own: usize,
    /// [`MAX_EDGES`].
    pub read: usize,
    /// [`MAX_SEARCH`].
    pub places: usize,
}

/// The bounds every quote is searched with.
pub const BOUNDS: Bounds = Bounds {
    hops: MAX_HOPS,
    into: MAX_INTO,
    own: MAX_OWN,
    read: MAX_EDGES,
    places: MAX_SEARCH,
};

/// Ties held in memory.
pub struct Held<'a>(pub &'a [Edge]);

impl Ties for Held<'_> {
    fn towards(
        &mut self,
        node: u64,
        least: u64,
        most: usize,
    ) -> Result<Vec<(usize, Edge)>, &'static str> {
        let mut found: Vec<(usize, Edge)> = self
            .0
            .iter()
            .enumerate()
            .filter(|(_, edge)| edge.to == node && edge.forwarding && edge.capacity >= least)
            .map(|(i, edge)| (i, edge.clone()))
            .collect();
        found.sort_by(|a, b| (b.1.capacity, a.1.from, a.0).cmp(&(a.1.capacity, b.1.from, b.0)));
        found.truncate(most);
        Ok(found)
    }
    fn between(&mut self, from: u64, to: u64) -> Result<Option<(usize, Edge)>, &'static str> {
        Ok(self
            .0
            .iter()
            .enumerate()
            .filter(|(_, edge)| edge.from == from && edge.to == to)
            .max_by_key(|(i, edge)| (edge.capacity, Reverse(*i)))
            .map(|(i, edge)| (i, edge.clone())))
    }
    fn out_of(&mut self, node: u64, least: u64, most: usize) -> Result<Vec<u64>, &'static str> {
        let mut found: Vec<u64> = self
            .0
            .iter()
            .filter(|edge| edge.from == node && edge.capacity >= least)
            .map(|edge| edge.to)
            .collect();
        found.sort_unstable();
        found.dedup();
        found.truncate(most);
        Ok(found)
    }
}

/// The cheapest way among ties held in memory.
pub fn find_route(
    edges: &[Edge],
    payer: u64,
    payee: u64,
    amount: u64,
) -> Result<Route, &'static str> {
    find_way(payer, payee, amount, &mut Held(edges), BOUNDS)
}

/// What `from` keeps of `amount` it passes on over a tie it keeps `ppm` of:
/// rounded up, as it is when the favor is recorded.
pub fn kept(amount: u64, ppm: u32) -> u64 {
    ((amount as u128 * ppm as u128 + PPM as u128 - 1) / PPM as u128) as u64
}

/// A place the search can go on from: `required` has to arrive at `node`,
/// which is `hops` ties from the payee.
struct Place {
    node: u64,
    required: u64,
    /// The place this one was reached from and the tie it was reached by.
    by: Option<(usize, usize)>,
}

/// The way from `payer` to `payee` for `amount`, searched from the payee
/// backwards, cheapest total first. See the module's words.
pub fn find_way(
    payer: u64,
    payee: u64,
    amount: u64,
    ties: &mut impl Ties,
    bounds: Bounds,
) -> Result<Route, &'static str> {
    if payer == payee {
        return Err("Choose someone other than yourself");
    }
    if amount == 0 || amount > MAX_AMOUNT {
        return Err("Payment amount must be positive and within range");
    }
    let mut places = vec![Place {
        node: payee,
        required: amount,
        by: None,
    }];
    // Cheapest first; of equal totals the shorter; of those the earlier.
    let mut queue = BinaryHeap::new();
    queue.push(Reverse((amount, 0_usize, 0_usize)));
    // Of an account, the (required, hops) of its places that are worth
    // going on from: none that another reaches with no more of both. (A
    // place with no more to move and no more ties behind it can take every
    // way the other can: less fits wherever more does, and what is kept of
    // less is no more.)
    let mut worth = BTreeMap::<u64, Vec<(u64, usize)>>::new();
    worth.insert(payee, vec![(amount, 0)]);
    // What was read, once for each account.
    let mut direct = BTreeMap::<u64, Option<(usize, Edge)>>::new();
    let mut listed = BTreeMap::<u64, Vec<(usize, Edge)>>::new();
    let mut own: Option<Vec<u64>> = None;
    let mut read = 0_usize;

    while let Some(Reverse((required, hops, at))) = queue.pop() {
        let node = places[at].node;
        // An account not asked about yet is asked about only while more
        // may be read.
        if !direct.contains_key(&node) {
            if read >= bounds.read {
                continue;
            }
            // 1. The payer's own tie with this account.
            read += 1;
            let tie = ties.between(payer, node)?;
            if tie.as_ref().is_some_and(|(_, edge)| {
                edge.from != payer || edge.to != node || edge.fee_ppm as u64 > PPM
            }) {
                return Err(BAD_EDGE);
            }
            direct.insert(node, tie);
        }
        // It costs nothing, and nothing still waiting is cheaper than
        // this place: with room, it ends the search.
        if let Some((i, edge)) = &direct[&node] {
            if edge.capacity >= required {
                let mut transfers = vec![(*i, required)];
                let mut place = at;
                while let Some((before, tie)) = places[place].by {
                    transfers.push((tie, places[before].required));
                    place = before;
                }
                return Ok(Route {
                    total: required,
                    transfers,
                });
            }
        }
        // (A tie more from here needs the payer's own after it.)
        if hops + 2 > bounds.hops {
            continue;
        }
        // 2. The ties into this account that can carry what has to arrive
        //    here. (Accounts come up with the least first, so what is
        //    listed now holds all that a later place here can use.)
        if !listed.contains_key(&node) {
            let mut into = ties.towards(node, required, bounds.into)?;
            if into
                .iter()
                .any(|(_, edge)| edge.to != node || edge.fee_ppm as u64 > PPM)
            {
                return Err(BAD_EDGE);
            }
            read += into.len();
            // 3. A list that is full may have been cut: the payer's own
            //    neighbours are looked up, so one of them is not missed
            //    for having less room than the roomiest.
            if into.len() >= bounds.into {
                if own.is_none() {
                    let found = ties.out_of(payer, amount, bounds.own)?;
                    read += found.len();
                    own = Some(found);
                }
                for &neighbour in own.iter().flatten() {
                    if neighbour == node || into.iter().any(|(_, edge)| edge.from == neighbour) {
                        continue;
                    }
                    read += 1;
                    if let Some((i, edge)) = ties.between(neighbour, node)? {
                        if edge.from != neighbour || edge.to != node || edge.fee_ppm as u64 > PPM {
                            return Err(BAD_EDGE);
                        }
                        into.push((i, edge));
                    }
                }
            }
            listed.insert(node, into);
        }
        for (i, edge) in &listed[&node] {
            // (One looked up by key may have less room, or not pass on.)
            if edge.capacity < required || !edge.forwarding {
                continue;
            }
            let Some(total) = required
                .checked_add(kept(required, edge.fee_ppm))
                .filter(|total| *total <= MAX_AMOUNT)
            else {
                continue;
            };
            // Worth going on from only if no place at that account needs
            // no more and has no more ties behind it.
            let known = worth.entry(edge.from).or_default();
            if known.iter().any(|&(r, h)| r <= total && h <= hops + 1) {
                continue;
            }
            if places.len() >= bounds.places {
                continue;
            }
            known.push((total, hops + 1));
            places.push(Place {
                node: edge.from,
                required: total,
                by: Some((at, *i)),
            });
            queue.push(Reverse((total, hops + 1, places.len() - 1)));
        }
    }
    Err(NO_WAY)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(from: u64, to: u64, capacity: u64, fee: u32) -> Edge {
        Edge {
            from,
            to,
            capacity,
            fee_ppm: fee,
            forwarding: true,
        }
    }

    /// Ties in memory that say what was asked of them.
    struct Watched<'a> {
        held: Held<'a>,
        /// (node, least) of every list asked for.
        lists: Vec<(u64, u64)>,
        /// How many ties were handed out, listed or looked up.
        read: usize,
        /// (from, to) of every tie looked up by key.
        lookups: Vec<(u64, u64)>,
    }
    fn watched(edges: &[Edge]) -> Watched<'_> {
        Watched {
            held: Held(edges),
            lists: vec![],
            read: 0,
            lookups: vec![],
        }
    }
    impl Ties for Watched<'_> {
        fn towards(
            &mut self,
            node: u64,
            least: u64,
            most: usize,
        ) -> Result<Vec<(usize, Edge)>, &'static str> {
            self.lists.push((node, least));
            let found = self.held.towards(node, least, most)?;
            self.read += found.len();
            Ok(found)
        }
        fn between(&mut self, from: u64, to: u64) -> Result<Option<(usize, Edge)>, &'static str> {
            self.lookups.push((from, to));
            let found = self.held.between(from, to)?;
            self.read += usize::from(found.is_some());
            Ok(found)
        }
        fn out_of(&mut self, node: u64, least: u64, most: usize) -> Result<Vec<u64>, &'static str> {
            self.held.out_of(node, least, most)
        }
    }

    /// What a way costs the payer, worked out from the ties alone; none
    /// where it is no way at all (a tie that does not follow, too little
    /// room, one that does not pass on, an account twice, too long).
    fn costs(edges: &[Edge], route: &Route, payer: u64, payee: u64, amount: u64) -> Option<u64> {
        costs_within(edges, route, payer, payee, amount, MAX_HOPS)
    }
    fn costs_within(
        edges: &[Edge],
        route: &Route,
        payer: u64,
        payee: u64,
        amount: u64,
        hops: usize,
    ) -> Option<u64> {
        let steps = &route.transfers;
        if steps.is_empty() || steps.len() > hops {
            return None;
        }
        let mut seen = vec![payer];
        let mut at = payer;
        for (position, (i, carried)) in steps.iter().enumerate() {
            let edge = &edges[*i];
            if edge.from != at || seen.contains(&edge.to) || *carried > edge.capacity {
                return None;
            }
            if position > 0 && !edge.forwarding {
                return None;
            }
            seen.push(edge.to);
            at = edge.to;
        }
        if at != payee || steps.last()?.1 != amount {
            return None;
        }
        // Backwards: what arrives at each account is what it passes on and
        // what it keeps.
        for position in (1..steps.len()).rev() {
            let passed = steps[position].1;
            if steps[position - 1].1 != passed + kept(passed, edges[steps[position].0].fee_ppm) {
                return None;
            }
        }
        (steps[0].1 == route.total).then_some(route.total)
    }

    /// Every simple way, walked forwards: the least a payer gives up.
    fn exhaustive(edges: &[Edge], payer: u64, payee: u64, amount: u64) -> Option<u64> {
        exhaustive_within(edges, payer, payee, amount, MAX_HOPS)
    }
    /// The same, of the ways of at most `hops` ties.
    fn exhaustive_within(
        edges: &[Edge],
        payer: u64,
        payee: u64,
        amount: u64,
        hops: usize,
    ) -> Option<u64> {
        fn walk(
            es: &[Edge],
            hops: usize,
            at: u64,
            dest: u64,
            amount: u64,
            seen: &mut Vec<u64>,
            path: &mut Vec<usize>,
            best: &mut Option<u64>,
        ) {
            if at == dest {
                let mut required = amount;
                for (position, &i) in path.iter().enumerate().rev() {
                    if required > es[i].capacity {
                        return;
                    }
                    if position > 0 {
                        required += (required * es[i].fee_ppm as u64 + PPM - 1) / PPM;
                    }
                }
                *best = Some(best.unwrap_or(u64::MAX).min(required));
                return;
            }
            if path.len() == hops {
                return;
            }
            for (i, edge) in es.iter().enumerate().filter(|(_, e)| e.from == at) {
                if seen.contains(&edge.to) || (!path.is_empty() && !edge.forwarding) {
                    continue;
                }
                seen.push(edge.to);
                path.push(i);
                walk(es, hops, edge.to, dest, amount, seen, path, best);
                path.pop();
                seen.pop();
            }
        }
        let mut best = None;
        walk(
            edges,
            hops,
            payer,
            payee,
            amount,
            &mut vec![payer],
            &mut vec![],
            &mut best,
        );
        best
    }

    fn next(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *seed >> 33
    }

    /// A network of `nodes` accounts (1..=nodes), a tie between two of
    /// them one time in `sparse`, at most one each way.
    fn network(seed: &mut u64, nodes: u64, sparse: u64) -> Vec<Edge> {
        let mut edges = Vec::new();
        for a in 1..=nodes {
            for b in 1..=nodes {
                if a != b && next(seed) % sparse == 0 {
                    let mut edge = e(a, b, 5 + next(seed) % 200, (next(seed) % 100_000) as u32);
                    edge.forwarding = next(seed) % 5 != 0;
                    edges.push(edge);
                }
            }
        }
        edges
    }

    #[test]
    fn only_accounts_on_the_way_towards_the_payer_are_asked_about() {
        let edges = [e(1, 2, 100, 0), e(2, 3, 100, 0), e(99, 100, 100, 0)];
        let mut ties = watched(&edges);
        let route = find_way(1, 3, 20, &mut ties, BOUNDS).unwrap();
        assert_eq!(route.total, 20);
        assert_eq!(ties.lists, vec![(3, 20)]);
        assert_eq!(ties.lookups, vec![(1, 3), (1, 2)]);
    }
    #[test]
    fn the_most_an_amount_may_be_is_exact_in_a_page() {
        assert!(MAX_AMOUNT <= MAX_EXACT);
        assert_eq!(MAX_EXACT, 9_007_199_254_740_991);
        // A balance, and what can flow across a tie, never leave 64 bits.
        assert!((MAX_AMOUNT as i128) * 2 < i64::MAX as i128);
    }
    #[test]
    fn direct_has_no_fee() {
        assert_eq!(
            find_route(&[e(1, 2, 100, 999999)], 1, 2, 5).unwrap().total,
            5
        );
    }
    #[test]
    fn favors_cheapest_total_not_fewest_hops() {
        let edges = [
            e(1, 2, 1000, 0),
            e(2, 4, 1000, 100000),
            e(1, 3, 1000, 0),
            e(3, 5, 1000, 10000),
            e(5, 4, 1000, 10000),
        ];
        let route = find_route(&edges, 1, 4, 100).unwrap();
        assert_eq!(route.total, 103); // 100 -> 101 -> 103, fees round up.
        assert_eq!(route.transfers, vec![(2, 103), (3, 101), (4, 100)]);
    }
    #[test]
    fn capacity_includes_upstream_fees() {
        assert!(find_route(&[e(1, 2, 100, 0), e(2, 3, 100, 10000)], 1, 3, 100).is_err());
    }
    #[test]
    fn seven_edges_allowed_eight_rejected() {
        let edges: Vec<_> = (1..=8).map(|i| e(i, i + 1, 100, 0)).collect();
        assert_eq!(
            find_route(&edges, 1, 8, 100).unwrap().transfers.len(),
            MAX_HOPS
        );
        let mut ties = watched(&edges);
        assert_eq!(find_way(1, 9, 100, &mut ties, BOUNDS).unwrap_err(), NO_WAY);
        // Nothing is listed for an account a way could not go on from: the
        // one six ties from the payee (3) is asked only for the payer's own.
        assert_eq!(
            ties.lists.iter().map(|(node, _)| *node).collect::<Vec<_>>(),
            [9, 8, 7, 6, 5, 4]
        );
        assert_eq!(ties.lookups.last(), Some(&(1, 3)));
    }
    /// A place reached with less to move but more ties behind it does not
    /// hide one reached with more to move and fewer: where the cheap way
    /// is too long, the dearer and shorter one is found.
    #[test]
    fn a_dearer_way_that_is_short_enough_is_not_hidden_by_a_cheaper_one_that_is_not() {
        let edges = [
            // The cheap way into 3: 3 -> 5 -> 4 -> 9, nothing kept.
            e(4, 9, 1000, 0),
            e(5, 4, 1000, 0),
            e(3, 5, 1000, 0),
            // The short one: 3 -> 2 -> 9, and 2 keeps a tenth.
            e(2, 9, 1000, 100_000),
            e(3, 2, 1000, 0),
            // The payer reaches 3 by way of 6.
            e(6, 3, 1000, 0),
            e(1, 6, 1000, 0),
        ];
        let way = |hops| {
            find_way(1, 9, 100, &mut Held(&edges), Bounds { hops, ..BOUNDS })
                .map(|route| (route.total, route.transfers.len()))
        };
        assert_eq!(way(7), Ok((100, 5)));
        assert_eq!(way(5), Ok((100, 5)));
        assert_eq!(way(4), Ok((110, 4)));
        assert_eq!(way(3), Err(NO_WAY));
    }
    /// In a network where everybody has a tie with everybody, few places
    /// are kept: one that needs no less and has no fewer ties behind it
    /// than another at the same account is not gone on from. (Without
    /// that the places to go on from multiply with every tie further,
    /// and a payer some ties away is not reached within the bound.)
    #[test]
    fn where_everybody_is_tied_to_everybody_few_places_are_kept() {
        // 12 accounts (2..=13), each with a tie into each other, nothing
        // kept; the payer reaches one of them (2) by way of 22, 21, 20.
        let mut edges = Vec::new();
        for a in 2..=13 {
            for b in 2..=13 {
                if a != b {
                    edges.push(e(a, b, 1000, 0));
                }
            }
        }
        edges.extend([
            e(22, 2, 1000, 0),
            e(21, 22, 1000, 0),
            e(20, 21, 1000, 0),
            e(1, 20, 1000, 0),
        ]);
        let few = Bounds {
            places: 40,
            ..BOUNDS
        };
        let route = find_way(1, 13, 100, &mut Held(&edges), few).unwrap();
        assert_eq!(costs(&edges, &route, 1, 13, 100), Some(100));
        assert_eq!(route.transfers.len(), 5);
        // And where 2 keeps something of what it passes on to 13, so that
        // the cheapest way goes round by another account first.
        for edge in edges
            .iter_mut()
            .filter(|edge| edge.from == 2 && edge.to == 13)
        {
            edge.fee_ppm = 50_000;
        }
        let route = find_way(1, 13, 100, &mut Held(&edges), few).unwrap();
        assert_eq!(costs(&edges, &route, 1, 13, 100), Some(100));
        assert_eq!(route.transfers.len(), 6);
    }
    /// What has to arrive somewhere is never more than the most an amount
    /// may be, though a tie may have room for more.
    #[test]
    fn what_has_to_arrive_is_never_above_the_most_an_amount_may_be() {
        let room = 2 * MAX_AMOUNT;
        // 2 keeps a millionth of what it passes on to 3.
        let edges = [e(1, 2, room, 0), e(2, 3, room, 1)];
        assert_eq!(find_route(&edges, 1, 3, MAX_AMOUNT).unwrap_err(), NO_WAY);
        // The most that can be shown by way of 2: with what 2 keeps of it,
        // exactly the most an amount may be or just under it.
        let mut most = MAX_AMOUNT - kept(MAX_AMOUNT, 1);
        while most + 1 + kept(most + 1, 1) <= MAX_AMOUNT {
            most += 1;
        }
        let total = find_route(&edges, 1, 3, most).unwrap().total;
        assert_eq!(total, most + kept(most, 1));
        assert!(total <= MAX_AMOUNT && total + 2 > MAX_AMOUNT, "{total}");
        assert_eq!(find_route(&edges, 1, 3, most + 1).unwrap_err(), NO_WAY);
        // Directly, the most itself.
        assert_eq!(
            find_route(&edges, 1, 2, MAX_AMOUNT).unwrap().total,
            MAX_AMOUNT
        );
        assert!(find_route(&edges, 1, 2, MAX_AMOUNT + 1).is_err());
        assert!(find_route(&edges, 1, 2, 0).is_err());
    }
    /// The keeper in memory gives what the search asks of a keeper.
    #[test]
    fn the_keeper_in_memory_lists_what_can_carry_it_the_roomiest_first() {
        let mut quiet = e(7, 2, 900, 0);
        quiet.forwarding = false;
        let edges = [
            e(3, 2, 50, 0),
            e(4, 2, 80, 0),
            quiet,
            e(5, 2, 80, 0),
            e(6, 2, 19, 0),
            e(4, 9, 500, 0),
            e(2, 4, 30, 0),
        ];
        let mut held = Held(&edges);
        let from =
            |found: Vec<(usize, Edge)>| found.iter().map(|(i, e)| (*i, e.from)).collect::<Vec<_>>();
        // With room for 20 and passing on: not 6 (19) and not 7 (it does
        // not pass on); of equal room the lower number first.
        assert_eq!(
            from(held.towards(2, 20, 10).unwrap()),
            [(1, 4), (3, 5), (0, 3)]
        );
        assert_eq!(from(held.towards(2, 51, 10).unwrap()), [(1, 4), (3, 5)]);
        assert_eq!(from(held.towards(2, 20, 2).unwrap()), [(1, 4), (3, 5)]);
        assert_eq!(from(held.towards(2, 81, 10).unwrap()), []);
        // By key: the tie whatever its room and whether or not it passes on.
        assert_eq!(
            held.between(7, 2).unwrap().map(|(i, e)| (i, e.capacity)),
            Some((2, 900))
        );
        assert_eq!(held.between(6, 2).unwrap().map(|(i, _)| i), Some(4));
        assert_eq!(held.between(2, 6).unwrap(), None);
        // Whom an account has a tie into, with room.
        assert_eq!(held.out_of(4, 1, 10).unwrap(), [2, 9]);
        assert_eq!(held.out_of(4, 81, 10).unwrap(), [9]);
        assert_eq!(held.out_of(4, 1, 1).unwrap(), [2]);
    }
    #[test]
    fn cycles_cannot_mint_fees() {
        let edges = [e(1, 2, 100, 0), e(2, 1, 100, 0), e(2, 3, 100, 0)];
        assert_eq!(find_route(&edges, 1, 3, 100).unwrap().transfers.len(), 2);
        assert!(find_route(&edges, 1, 1, 100).is_err());
    }
    #[test]
    fn forwarding_pause_still_allows_own_payments() {
        let mut edge = e(2, 3, 100, 0);
        edge.forwarding = false;
        assert!(find_route(&[e(1, 2, 100, 0), edge.clone()], 1, 3, 1).is_err());
        assert!(find_route(&[edge], 2, 3, 1).is_ok());
    }
    #[test]
    fn a_failure_of_the_keeper_is_the_searchs_and_no_way_is_made_up() {
        struct Broken;
        impl Ties for Broken {
            fn towards(
                &mut self,
                _: u64,
                _: u64,
                _: usize,
            ) -> Result<Vec<(usize, Edge)>, &'static str> {
                Err("database query budget exceeded")
            }
            fn between(&mut self, _: u64, _: u64) -> Result<Option<(usize, Edge)>, &'static str> {
                Ok(None)
            }
            fn out_of(&mut self, _: u64, _: u64, _: usize) -> Result<Vec<u64>, &'static str> {
                Ok(vec![])
            }
        }
        assert_eq!(
            find_way(1, 3, 1, &mut Broken, BOUNDS).unwrap_err(),
            "database query budget exceeded"
        );
    }
    #[test]
    fn a_tie_that_is_not_what_was_asked_for_is_refused() {
        struct Wrong(Edge, bool);
        impl Ties for Wrong {
            fn towards(
                &mut self,
                _: u64,
                _: u64,
                _: usize,
            ) -> Result<Vec<(usize, Edge)>, &'static str> {
                Ok(if self.1 {
                    vec![]
                } else {
                    vec![(0, self.0.clone())]
                })
            }
            fn between(&mut self, _: u64, _: u64) -> Result<Option<(usize, Edge)>, &'static str> {
                Ok(self.1.then(|| (0, self.0.clone())))
            }
            fn out_of(&mut self, _: u64, _: u64, _: usize) -> Result<Vec<u64>, &'static str> {
                Ok(vec![])
            }
        }
        // Into another account, from another account, keeping more than all.
        for edge in [e(5, 99, 100, 0), e(5, 2, 100, 1_000_001)] {
            assert_eq!(
                find_way(1, 2, 1, &mut Wrong(edge, false), BOUNDS).unwrap_err(),
                BAD_EDGE
            );
        }
        for edge in [e(1, 99, 100, 0), e(7, 2, 100, 0), e(1, 2, 100, 1_000_001)] {
            assert_eq!(
                find_way(1, 2, 1, &mut Wrong(edge, true), BOUNDS).unwrap_err(),
                BAD_EDGE
            );
        }
        // And what is looked up of a neighbour of the payer's at a full list.
        struct WrongNeighbour(Edge);
        impl Ties for WrongNeighbour {
            fn towards(
                &mut self,
                node: u64,
                _: u64,
                _: usize,
            ) -> Result<Vec<(usize, Edge)>, &'static str> {
                Ok(if node == 2 {
                    vec![(0, e(50, 2, 100, 0))]
                } else {
                    vec![]
                })
            }
            fn between(
                &mut self,
                from: u64,
                to: u64,
            ) -> Result<Option<(usize, Edge)>, &'static str> {
                Ok((from == 7 && to == 2).then(|| (1, self.0.clone())))
            }
            fn out_of(&mut self, _: u64, _: u64, _: usize) -> Result<Vec<u64>, &'static str> {
                Ok(vec![7])
            }
        }
        let full = Bounds { into: 1, ..BOUNDS };
        for edge in [e(7, 99, 100, 0), e(8, 2, 100, 0), e(7, 2, 100, 1_000_001)] {
            assert_eq!(
                find_way(1, 2, 1, &mut WrongNeighbour(edge), full).unwrap_err(),
                BAD_EDGE
            );
        }
        // (The same keeper with the tie it was asked for is taken.)
        assert_eq!(
            find_way(1, 2, 1, &mut WrongNeighbour(e(7, 2, 100, 0)), full).unwrap_err(),
            NO_WAY
        );
    }

    // ------------------------------------------- only what can carry it

    /// The owner's rule: "no edge below the amount that needs to move need
    /// be considered". The only way has a first tie with room and a later
    /// one below the amount: there is no way, and the tie below the amount
    /// is never handed to the search.
    #[test]
    fn a_tie_below_the_amount_is_never_read() {
        let edges = [e(1, 2, 100, 0), e(2, 3, 10, 0)];
        let mut ties = watched(&edges);
        assert_eq!(find_way(1, 3, 20, &mut ties, BOUNDS).unwrap_err(), NO_WAY);
        assert_eq!(ties.lists, vec![(3, 20)]);
        assert_eq!(ties.read, 0);
        // With room it is the way.
        let edges = [e(1, 2, 100, 0), e(2, 3, 20, 0)];
        assert_eq!(find_route(&edges, 1, 3, 20).unwrap().total, 20);
    }

    /// What has to arrive grows by what is kept on the way, and so does
    /// what a tie further back must have room for.
    #[test]
    fn further_back_a_tie_needs_room_for_what_is_kept_as_well() {
        // 3 keeps 10% of what it passes on to 4: 110 must arrive at 3.
        let edges = [e(1, 2, 1000, 0), e(2, 3, 109, 0), e(3, 4, 1000, 100_000)];
        let mut ties = watched(&edges);
        assert_eq!(find_way(1, 4, 100, &mut ties, BOUNDS).unwrap_err(), NO_WAY);
        assert_eq!(ties.lists, vec![(4, 100), (3, 110)]);
        assert_eq!(ties.read, 1);
        let edges = [e(1, 2, 1000, 0), e(2, 3, 110, 0), e(3, 4, 1000, 100_000)];
        assert_eq!(find_route(&edges, 1, 4, 100).unwrap().total, 110);
    }

    /// Ties that cannot carry the favor cost a quote nothing, however many.
    #[test]
    fn ties_without_room_do_not_count() {
        // 30,000 accounts with a tie into the payee that has no room for
        // 20, and the payer's own with room.
        let mut edges: Vec<Edge> = (0..30_000).map(|i| e(1000 + i, 2, 19, 0)).collect();
        edges.push(e(1, 2, 20, 0));
        let mut ties = watched(&edges);
        assert_eq!(find_way(1, 2, 20, &mut ties, BOUNDS).unwrap().total, 20);
        assert_eq!((ties.read, ties.lists.len()), (1, 0));
        // And by way of one account: one list of one tie, two lookups.
        edges.pop();
        edges.push(e(1, 3, 50, 0));
        edges.push(e(3, 2, 50, 0));
        let mut ties = watched(&edges);
        assert_eq!(find_way(1, 2, 20, &mut ties, BOUNDS).unwrap().total, 20);
        assert_eq!(ties.lists, vec![(2, 20)]);
        assert_eq!(ties.read, 2);
    }

    /// An account with more ties that CAN carry the favor than are listed
    /// is still quoted to: directly, and by way of a neighbour of the
    /// payer's that is not among the roomiest.
    #[test]
    fn a_hub_is_quoted_to_and_through() {
        // 30,000 accounts pass favors on to the hub (2), each with more
        // room than the payer's neighbour (3) has.
        let mut edges: Vec<Edge> = (0..30_000).map(|i| e(1000 + i, 2, 500, 0)).collect();
        edges.push(e(1, 2, 20, 0));
        let direct = edges.len() - 1;
        let mut ties = watched(&edges);
        let route = find_way(1, 2, 20, &mut ties, BOUNDS).unwrap();
        assert_eq!(route.transfers, vec![(direct, 20)]);
        assert_eq!(ties.read, 1);

        // The payer has no tie with the hub; its neighbour 3 has, with
        // less room than the 30,000.
        edges.pop();
        edges.push(e(1, 3, 100, 0));
        edges.push(e(3, 2, 25, 10_000));
        let mut ties = watched(&edges);
        let route = find_way(1, 2, 20, &mut ties, BOUNDS).unwrap();
        assert_eq!(costs(&edges, &route, 1, 2, 20), Some(21));
        // The hub's list was cut at the roomiest, and 3 was looked up.
        assert_eq!(ties.read, MAX_INTO + 2);
        assert!(ties.lookups.contains(&(3, 2)));

        // The shop (4) is at the hub, the payer's neighbour too.
        edges.push(e(2, 4, 1000, 0));
        let mut ties = watched(&edges);
        let route = find_way(1, 4, 20, &mut ties, BOUNDS).unwrap();
        assert_eq!(costs(&edges, &route, 1, 4, 20), Some(21));
        assert_eq!(route.transfers.len(), 3);
    }

    /// When all that may be read is read, nothing more is, and no way is
    /// made up.
    #[test]
    fn the_bound_on_what_is_read_holds_and_fails_closed() {
        // A chain 1 -> 2 -> ... -> 6, each account with 50 other ties
        // into it that have room.
        let mut edges: Vec<Edge> = (1..6).map(|i| e(i, i + 1, 100, 0)).collect();
        for node in 2..=6 {
            for i in 0..50 {
                edges.push(e(node * 1000 + i, node, 100, 0));
            }
        }
        let all = find_route(&edges, 1, 6, 10).unwrap();
        assert_eq!(all.transfers.len(), 5);
        for read in [0, 1, 10, 60, 120] {
            let mut ties = watched(&edges);
            let bounds = Bounds { read, ..BOUNDS };
            assert_eq!(
                find_way(1, 6, 10, &mut ties, bounds).unwrap_err(),
                NO_WAY,
                "{read}"
            );
            // (The last account asked about is asked for its list whole:
            // the bound is passed by at most that.)
            assert!(ties.read <= read + 51, "{read}: {}", ties.read);
            assert_eq!(ties.read == 0, read == 0);
        }
        // And the places kept to go on from.
        let bounds = Bounds {
            places: 3,
            ..BOUNDS
        };
        assert_eq!(
            find_way(1, 6, 10, &mut Held(&edges), bounds).unwrap_err(),
            NO_WAY
        );
    }

    /// The same ties, kept in another order, give the same way.
    #[test]
    fn the_order_the_ties_are_kept_in_changes_nothing() {
        let mut seed = 11;
        for _ in 0..300 {
            let edges = network(&mut seed, 7, 3);
            let turned: Vec<Edge> = edges.iter().rev().cloned().collect();
            let a = find_route(&edges, 1, 7, 20);
            let b = find_route(&turned, 1, 7, 20);
            let ways = |edges: &[Edge], r: &Result<Route, &'static str>| {
                r.as_ref().ok().map(|r| {
                    (
                        r.total,
                        r.transfers
                            .iter()
                            .map(|(i, amount)| (edges[*i].from, edges[*i].to, *amount))
                            .collect::<Vec<_>>(),
                    )
                })
            };
            assert_eq!(ways(&edges, &a), ways(&turned, &b));
        }
    }

    // ------------------------------------------- against every simple way

    /// With nothing cut, the way found costs exactly what the cheapest of
    /// all simple ways costs, and is a way: on random networks, with ties
    /// that do not pass on, amounts of several sizes and what is kept
    /// rounded up.
    #[test]
    fn agrees_with_every_simple_way() {
        let mut seed = 42_u64;
        let mut found = 0;
        let mut none = 0;
        for round in 0..1500 {
            let nodes = 5 + round % 4;
            let edges = network(&mut seed, nodes, 2 + round % 3);
            let amount = 1 + next(&mut seed) % 120;
            let best = exhaustive(&edges, 1, nodes, amount);
            let route = find_route(&edges, 1, nodes, amount);
            assert_eq!(route.as_ref().ok().map(|r| r.total), best, "round {round}");
            match route {
                Ok(route) => {
                    assert_eq!(
                        costs(&edges, &route, 1, nodes, amount),
                        best,
                        "round {round}"
                    );
                    found += 1;
                }
                Err(why) => {
                    assert_eq!(why, NO_WAY);
                    none += 1;
                }
            }
        }
        // (Both happen, so neither half of the comparison is idle.)
        assert!(found > 300 && none > 300, "{found} found, {none} not");
    }

    /// The same where a way may have fewer ties than the cheapest one has:
    /// the cheapest of the ways that are short enough is found (a place
    /// reached with less to move but more ties behind it does not hide one
    /// reached with more to move and fewer).
    #[test]
    fn agrees_with_every_simple_way_that_is_short_enough() {
        let mut seed = 99_u64;
        let (mut shorter_is_dearer, mut found, mut none) = (0, 0, 0);
        for round in 0..3000 {
            let nodes = 6 + round % 3;
            let hops = 1 + (round % 5) as usize;
            let edges = network(&mut seed, nodes, 2 + round % 2);
            let amount = 1 + next(&mut seed) % 120;
            let best = exhaustive_within(&edges, 1, nodes, amount, hops);
            let bounds = Bounds { hops, ..BOUNDS };
            let route = find_way(1, nodes, amount, &mut Held(&edges), bounds);
            assert_eq!(route.as_ref().ok().map(|r| r.total), best, "round {round}");
            match route {
                Ok(route) => {
                    assert_eq!(
                        costs_within(&edges, &route, 1, nodes, amount, hops),
                        best,
                        "round {round}"
                    );
                    found += 1;
                }
                Err(why) => {
                    assert_eq!(why, NO_WAY);
                    none += 1;
                }
            }
            shorter_is_dearer += usize::from(best != exhaustive(&edges, 1, nodes, amount));
        }
        // (The limit does decide in these networks, and both outcomes
        // happen.)
        assert!(shorter_is_dearer > 100, "{shorter_is_dearer}");
        assert!(found > 300 && none > 300, "{found} found, {none} not");
    }

    /// With lists cut short, a way found is still a way and costs what it
    /// says, never less than the cheapest; and with the payer's neighbours
    /// looked up, a way of at most two ties is never missed.
    #[test]
    fn a_cut_list_never_makes_a_wrong_way() {
        let mut seed = 7_u64;
        let (mut dearer, mut missed) = (0, 0);
        for round in 0..1500 {
            let nodes = 6 + round % 3;
            let edges = network(&mut seed, nodes, 2);
            let amount = 1 + next(&mut seed) % 60;
            let best = exhaustive(&edges, 1, nodes, amount);
            let bounds = Bounds {
                into: 1 + (round % 2) as usize,
                ..BOUNDS
            };
            match find_way(1, nodes, amount, &mut Held(&edges), bounds) {
                Ok(route) => {
                    let total = costs(&edges, &route, 1, nodes, amount);
                    assert_eq!(total, Some(route.total), "round {round}");
                    assert!(
                        best.is_some_and(|best| best <= route.total),
                        "round {round}"
                    );
                    dearer += usize::from(best != Some(route.total));
                }
                Err(why) => {
                    assert_eq!(why, NO_WAY);
                    missed += usize::from(best.is_some());
                    // A way of one tie or two is found whatever was cut.
                    let short = edges.iter().any(|a| {
                        a.from == 1
                            && ((a.to == nodes && a.capacity >= amount)
                                || edges.iter().any(|b| {
                                    b.from == a.to
                                        && b.to == nodes
                                        && b.forwarding
                                        && b.capacity >= amount
                                        && a.capacity >= amount + kept(amount, b.fee_ppm)
                                }))
                    });
                    assert!(!short, "round {round}");
                }
            }
        }
        // (The cut does bite in these networks: the test is not idle.)
        assert!(dearer + missed > 0, "{dearer} dearer, {missed} missed");
    }
}
