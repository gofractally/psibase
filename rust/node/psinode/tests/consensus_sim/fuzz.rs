//! The fuzzer (the C++ `bft_fuzz.cpp` / `joint_bft_fuzz.cpp`, as tests of
//! this harness): from a seed, a set of producers, a time of chaos, and
//! then a network that behaves.
//!
//! During the chaos, at random: partitions, latency and jitter (the frames
//! of different connections overtake each other), nodes killed and started again with their record,
//! and up to `f` faulty producers. A faulty producer is either
//!
//! * a **byzantine** one: it is not run as a node; a scripted peer
//!   connected to every node speaks for it ([`Byzantine`]): blocks on any
//!   block it knows, in any view, two different ones to different nodes,
//!   with a transaction that does not execute, or with a forged proof;
//!   prepares and commits for any block, conflicting ones included; view
//!   changes that name no block, an old block or any block, with any term
//!   and with the prepares it has seen or none; and anything it has seen,
//!   again, to anyone. It uses only its own name: the producers here have
//!   no key, so the name is all a signature is, and what the others
//!   "signed" it can only repeat as it received it; or
//! * a **forgetful** one: a real node that is killed and started again
//!   without its consensus record and without the wait.
//!
//! What is checked: after every step, that no two honest nodes have
//! different irreversible blocks at one height and that none moves back
//! (`Sim::check_invariants`), and that no honest node stops on a consensus
//! failure; after the chaos, with every node up and connected and the
//! byzantine producer silent, that the chain advances within a bound and
//! the nodes come to one head.
//!
//! A failure prints its seed. `SIM_FUZZ_SEED=<seed> SIM_FUZZ_KIND=<kind>
//! cargo test -p psinode --test consensus_sim fuzz_one_seed -- --ignored`
//! runs it again (with `SIM_LOG=1` for the log).

use crate::harness::*;
use psibase::{AccountNumber, BlockInfo, Checksum256, ConsensusData, SignedBlock, TermNum};
use psinode_net::{BlockConfirm, ExtendedBlockId, HelloRequest, Message};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// CFT producers; partitions, latency, kills.
    Cft,
    /// BFT producers of which up to f are byzantine.
    Bft,
    /// Four BFT producers of which one is forgetful.
    Forgetful,
    /// A change of the producers or of the algorithm made during the
    /// chaos, with a byzantine producer where the sets tolerate one.
    Joint,
    /// Four BFT producers of which TWO are byzantine: more than the one
    /// that four tolerate. Not one of [`KINDS`]: nothing is promised here,
    /// and the run is there to show that the checks of this harness see a
    /// chain that forks (`fuzz_sees_the_fork_that_too_many_byzantine_producers_make`).
    TooManyByzantine,
}

pub const KINDS: [Kind; 4] = [Kind::Cft, Kind::Bft, Kind::Forgetful, Kind::Joint];

fn kind_named(name: &str) -> Kind {
    match name {
        "cft" => Kind::Cft,
        "bft" => Kind::Bft,
        "forgetful" => Kind::Forgetful,
        "joint" => Kind::Joint,
        "too-many-byzantine" => Kind::TooManyByzantine,
        other => panic!("SIM_FUZZ_KIND={other}: one of cft, bft, forgetful, joint"),
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Cft => "cft",
        Kind::Bft => "bft",
        Kind::Forgetful => "forgetful",
        Kind::Joint => "joint",
        Kind::TooManyByzantine => "too-many-byzantine",
    }
}

// ---------------------------------------------------------------------------
// The byzantine producer
// ---------------------------------------------------------------------------

struct Byzantine {
    name: String,
    puppet: usize,
    /// The producers, in the order that gives the leader of a view.
    producers: Vec<AccountNumber>,
    /// Every block it knows, with the consensus state after it.
    pool: Vec<BlockArg>,
    known: BTreeSet<Checksum256>,
    /// Who it has seen prepare / commit each block.
    prepares: BTreeMap<Checksum256, BTreeSet<AccountNumber>>,
    commits: BTreeMap<Checksum256, BTreeSet<AccountNumber>>,
    /// Messages it has seen, to send again.
    seen: Vec<Message>,
    max_term: TermNum,
    /// The other byzantine producers: they act as one, and this one signs
    /// with their names too where it says so (`split`).
    allies: Vec<String>,
    /// What it has sent, by kind (for the report of a run).
    sent: BTreeMap<&'static str, u64>,
}

impl Byzantine {
    fn new(sim: &mut Sim, name: &str, producers: &ConsensusData, root: BlockArg) -> Byzantine {
        let puppet = sim.add_puppet(name);
        let mut producers = producer_names(producers);
        producers.sort();
        let mut known = BTreeSet::new();
        known.insert(root.info.blockId);
        Byzantine {
            name: name.to_string(),
            puppet,
            producers,
            pool: vec![root],
            known,
            prepares: BTreeMap::new(),
            commits: BTreeMap::new(),
            seen: Vec::new(),
            max_term: 0,
            allies: Vec::new(),
            sent: BTreeMap::new(),
        }
    }

    fn me(&self) -> AccountNumber {
        account(&self.name)
    }

    /// A link to every node that is up: a node that was started again, or
    /// that dropped the peer for what it sent, gets a new one. It tells
    /// each node that it has nothing, so that it is sent every block.
    fn connect(&self, sim: &mut Sim) {
        for index in 0..sim.nodes.len() {
            if sim.nodes[index].up()
                && sim
                    .link_between(End::Puppet(self.puppet), End::Node(index))
                    .is_none()
            {
                let link = sim.connect_puppet(self.puppet, index);
                sim.puppet_send_on(
                    link,
                    &Message::Hello(HelloRequest {
                        xid: ExtendedBlockId {
                            _id: Checksum256::default(),
                            _num: 1,
                        },
                        committed: true,
                    }),
                );
            }
        }
    }

    fn links(&self, sim: &Sim) -> Vec<usize> {
        (0..sim.nodes.len())
            .filter_map(|index| sim.link_between(End::Puppet(self.puppet), End::Node(index)))
            .collect()
    }

    fn learn_block(&mut self, block: &SignedBlock) {
        let info = BlockInfo::new(block.block.header.clone());
        if self.known.contains(&info.blockId) {
            return;
        }
        let Some(parent) = self
            .pool
            .iter()
            .find(|arg| arg.info.blockId == info.header.previous)
        else {
            return;
        };
        // The consensus state after the block, as `make_block_with` has it.
        let mut state = parent.state.clone();
        if state
            .next
            .as_ref()
            .is_some_and(|next| next.blockNum <= parent.info.header.commitNum)
        {
            state.current = state.next.take().expect("checked").consensus;
        }
        if let Some(consensus) = &info.header.newConsensus {
            state.next = Some(psibase::PendingConsensus {
                consensus: consensus.clone(),
                blockNum: info.header.blockNum,
            });
        }
        self.max_term = self.max_term.max(info.header.term);
        self.known.insert(info.blockId);
        self.pool.push(BlockArg { info, state });
    }

    fn learn(&mut self, message: Message) {
        match &message {
            Message::Block(block) => {
                if let Ok(block) = psio::from_pssz::<SignedBlock>(block.block.bytes()) {
                    self.learn_block(&block);
                }
                // (a block is sent again as it was received: `seen`)
            }
            Message::Prepare(signed) => {
                if let Ok(data) = signed.unpack() {
                    self.prepares
                        .entry(data.block_id)
                        .or_default()
                        .insert(data.producer);
                }
            }
            Message::Commit(signed) => {
                if let Ok(data) = signed.unpack() {
                    self.commits
                        .entry(data.block_id)
                        .or_default()
                        .insert(data.producer);
                }
            }
            Message::ViewChange(signed) => {
                if let Ok(data) = signed.unpack() {
                    // (not above what a node may be in: a lie of its own
                    // that comes back does not raise it)
                    if data.producer != self.me() {
                        self.max_term = self.max_term.max(data.term);
                    }
                }
            }
            Message::RoutingEnvelope(envelope) => {
                if let Ok(Some(inner)) = psinode_net::decode_native(&envelope.data) {
                    self.learn(inner);
                }
                return;
            }
            _ => return,
        }
        if self.seen.len() < 400 {
            self.seen.push(message);
        } else {
            // (deterministic: the oldest goes)
            self.seen.remove(0);
            self.seen.push(message);
        }
    }

    /// Takes in what the nodes sent it.
    fn listen(&mut self, sim: &mut Sim) {
        let received = std::mem::take(&mut sim.puppets[self.puppet].received);
        for (_, message) in received {
            self.learn(message);
        }
    }

    /// A block it knows: mostly a recent one.
    fn some_block(&self, rng: &mut Rng) -> BlockArg {
        let n = self.pool.len() as u64;
        let index = if rng.chance(0.75) {
            n - 1 - rng.below(n.min(6))
        } else {
            rng.below(n)
        };
        self.pool[index as usize].clone()
    }

    /// A view: the highest it has seen, one near it, or one it leads.
    fn some_term(&self, rng: &mut Rng) -> TermNum {
        match rng.below(5) {
            0 => self.max_term,
            1 => self.max_term + 1,
            2 => self.max_term.saturating_sub(1),
            3 => {
                // the next view this producer leads
                let n = self.producers.len().max(1) as u32;
                let mine = self
                    .producers
                    .iter()
                    .position(|p| *p == self.me())
                    .unwrap_or(0) as u32;
                let mut term = self.max_term;
                while term % n != mine {
                    term += 1;
                }
                term
            }
            _ => self.max_term + rng.below(4) as u32,
        }
    }

    fn count(&mut self, what: &'static str) {
        *self.sent.entry(what).or_default() += 1;
    }

    /// Sends to a random set of the nodes: at least one.
    fn send_some(&self, sim: &mut Sim, rng: &mut Rng, message: &Message) {
        let links = self.links(sim);
        if links.is_empty() {
            return;
        }
        let first = *rng.pick(&links);
        for link in links {
            if link == first || rng.chance(0.6) {
                sim.puppet_send_on(link, message);
            }
        }
    }

    /// The names it may put in a list of confirmations of a block: those
    /// it has seen sign, and its own.
    fn signers(
        &self,
        seen: Option<&BTreeSet<AccountNumber>>,
        rng: &mut Rng,
    ) -> Vec<psinode_net::ProducerConfirm> {
        let mut names: BTreeSet<AccountNumber> = seen.cloned().unwrap_or_default();
        names.insert(self.me());
        let mut list: Vec<psinode_net::ProducerConfirm> = names
            .into_iter()
            .map(|producer| psinode_net::ProducerConfirm {
                producer,
                signature: Vec::new(),
            })
            .collect();
        // sometimes its own name again, to fill the list
        if rng.chance(0.3) {
            let mine = psinode_net::ProducerConfirm {
                producer: self.me(),
                signature: Vec::new(),
            };
            let at = list
                .iter()
                .position(|c| c.producer == self.me())
                .unwrap_or(0);
            for _ in 0..1 + rng.below(3) {
                list.insert(at, mine.clone());
            }
        }
        list
    }

    /// The attack that more than f byzantine producers win and f do not:
    /// a view of its own, started on a block that was prepared, and in it
    /// two blocks of one height, each shown to a part of the nodes as
    /// prepared and committed by this producer and its allies.
    fn split(&mut self, sim: &mut Sim, rng: &mut Rng) {
        let links = self.links(sim);
        if links.is_empty() {
            return;
        }
        // The newest block that somebody else was seen to prepare.
        let Some(prev) = self
            .pool
            .iter()
            .rev()
            .find(|block| {
                self.prepares
                    .get(&block.info.blockId)
                    .is_some_and(|who| who.iter().any(|p| *p != self.me()))
            })
            .cloned()
        else {
            return;
        };
        // The next view that this producer leads.
        let n = self.producers.len().max(1) as u32;
        let mine = self
            .producers
            .iter()
            .position(|p| *p == self.me())
            .unwrap_or(0) as u32;
        let mut term = self.max_term + 1;
        while term % n != mine {
            term += 1;
        }
        let mut gang: Vec<String> = vec![self.name.clone()];
        gang.extend(self.allies.iter().cloned());
        let mut preparers: BTreeSet<AccountNumber> = self
            .prepares
            .get(&prev.info.blockId)
            .cloned()
            .unwrap_or_default();
        preparers.extend(gang.iter().map(|name| account(name)));
        let preparers: Vec<String> = preparers.iter().map(|p| p.to_string()).collect();
        let preparers: Vec<&str> = preparers.iter().map(|p| p.as_str()).collect();
        for name in &gang {
            let msg = make_view_change_prepared(name, term, &prev.info, &preparers);
            for &link in &links {
                sim.puppet_send_on(link, &msg);
            }
        }
        let one = make_block(&prev, &self.name, term);
        let mut two = one.clone();
        two.block.block.header.time = psibase::BlockTime::from_ticks(
            one.block.block.header.time.ticks() + 1 + u32::try_from(rng.below(3)).unwrap(),
        );
        for (i, &link) in links.iter().enumerate() {
            let block = if (i + rng.below(2) as usize) % 2 == 0 {
                &one
            } else {
                &two
            };
            sim.puppet_send_on(link, &block.message());
            for name in &gang {
                sim.puppet_send_on(link, &make_prepare(block, name));
            }
            for name in &gang {
                sim.puppet_send_on(link, &make_commit(block, name));
            }
        }
        self.max_term = term;
        for block in [one, two] {
            self.known.insert(block.id());
            self.pool.push(block.arg());
        }
        self.count("split");
    }

    fn act(&mut self, sim: &mut Sim, rng: &mut Rng) {
        match rng.below(15) {
            14 => self.split(sim, rng),
            0..=2 => {
                // A block on a block it knows.
                let prev = self.some_block(rng);
                let term = self.some_term(rng);
                let mut options = BlockOptions::default();
                let mut valid = true;
                match rng.below(10) {
                    0 => {
                        options.transactions.push(invalid_trx());
                        valid = false;
                        self.count("block that does not execute");
                    }
                    1 => {
                        // a proof that the block before is irreversible
                        let commits = self.signers(self.commits.get(&prev.info.blockId), rng);
                        options.commit_num = Some(prev.info.header.blockNum);
                        options.confirm = Some(BlockConfirm {
                            blockNum: prev.info.header.blockNum,
                            commits,
                            nextCommits: None,
                            aggregate: None,
                            nextAggregate: None,
                        });
                        self.count("block with a proof");
                    }
                    2 => {
                        // says more is irreversible than is
                        options.commit_num = Some(prev.info.header.blockNum);
                        self.count("block that claims irreversibility");
                    }
                    _ => self.count("block"),
                }
                let block = make_block_with(&prev, &self.name, term, options);
                self.send_some(sim, rng, &block.message());
                if rng.chance(0.4) {
                    // another block of the same view and height, to others
                    // (any other one: `make_sibling` wants a greater id,
                    // and there may be none within its reach)
                    let mut sibling = block.clone();
                    sibling.block.block.header.time = psibase::BlockTime::from_ticks(
                        block.block.block.header.time.ticks()
                            + 1
                            + u32::try_from(rng.below(3)).unwrap(),
                    );
                    self.send_some(sim, rng, &sibling.message());
                    if valid {
                        self.known.insert(sibling.id());
                        self.pool.push(sibling.arg());
                    }
                    self.count("sibling block");
                }
                if valid {
                    self.known.insert(block.id());
                    self.pool.push(block.arg());
                }
            }
            3 | 4 => {
                let id = self.some_block(rng).info.blockId;
                self.send_some(sim, rng, &make_prepare_id(&id, &self.name));
                self.count("prepare");
            }
            5 | 6 => {
                let id = self.some_block(rng).info.blockId;
                self.send_some(sim, rng, &make_commit_id(&id, &self.name));
                self.count("commit");
            }
            7 => {
                // Two blocks of one height, prepared and committed both.
                let a = self.some_block(rng);
                let others: Vec<&BlockArg> = self
                    .pool
                    .iter()
                    .filter(|b| {
                        b.info.header.blockNum == a.info.header.blockNum
                            && b.info.blockId != a.info.blockId
                    })
                    .collect();
                if let Some(b) = others.first() {
                    let (a, b) = (a.info.blockId, b.info.blockId);
                    for id in [a, b] {
                        self.send_some(sim, rng, &make_prepare_id(&id, &self.name));
                        self.send_some(sim, rng, &make_commit_id(&id, &self.name));
                    }
                    self.count("double prepare and commit");
                }
            }
            8..=10 => {
                let term = self.some_term(rng);
                let mut msg = view_change(&self.name, term);
                match rng.below(6) {
                    0 => self.count("view change, no block"),
                    1 => {
                        // no block, and a term (gofractally/psibase#2450)
                        msg.best_prepared_term = if rng.chance(0.5) {
                            u32::MAX
                        } else {
                            rng.below(u64::from(term) + 2) as u32
                        };
                        self.count("view change, no block and a term");
                    }
                    2 => {
                        // a block with the prepares it has seen
                        let block = self.some_block(rng);
                        msg.best_prepared = block.info.blockId;
                        msg.best_prepared_term = block.info.header.term;
                        msg.prepares = self.signers(self.prepares.get(&block.info.blockId), rng);
                        self.count("view change, a block with prepares");
                    }
                    3 => {
                        // a block, a term that is not its own, no prepares
                        let block = self.some_block(rng);
                        msg.best_prepared = block.info.blockId;
                        msg.best_prepared_term = if rng.chance(0.5) {
                            u32::MAX
                        } else {
                            block.info.header.term + rng.below(4) as u32
                        };
                        self.count("view change, a block and another term");
                    }
                    4 => {
                        // an old block (irreversible and dropped by now) and a term
                        let n = self.pool.len() as u64;
                        let block = &self.pool[rng.below(n.min(4)) as usize];
                        msg.best_prepared = block.info.blockId;
                        msg.best_prepared_term = if rng.chance(0.5) {
                            u32::MAX
                        } else {
                            self.max_term + 1
                        };
                        self.count("view change, an old block and a term");
                    }
                    _ => {
                        // a block nobody has
                        let mut id = [0u8; 32];
                        for chunk in id.chunks_mut(8) {
                            chunk.copy_from_slice(&rng.next().to_le_bytes());
                        }
                        let num = self.pool.last().map_or(2, |b| b.info.header.blockNum)
                            + rng.below(3) as u32;
                        id[..4].copy_from_slice(&num.to_be_bytes());
                        msg.best_prepared = Checksum256::from(id);
                        msg.best_prepared_term = self.some_term(rng);
                        self.count("view change, an unknown block");
                    }
                }
                self.send_some(sim, rng, &signed_view_change(&msg));
            }
            11 | 12 => {
                // Something it has seen, again.
                if !self.seen.is_empty() {
                    let message = rng.pick(&self.seen).clone();
                    self.send_some(sim, rng, &message);
                    self.count("replay");
                }
            }
            _ => {
                // A commit for a block nobody has.
                let mut id = [0u8; 32];
                for chunk in id.chunks_mut(8) {
                    chunk.copy_from_slice(&rng.next().to_le_bytes());
                }
                let num = self.pool.last().map_or(2, |b| b.info.header.blockNum) + 1;
                id[..4].copy_from_slice(&num.to_be_bytes());
                self.send_some(
                    sim,
                    rng,
                    &make_commit_id(&Checksum256::from(id), &self.name),
                );
                self.count("commit of an unknown block");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// One run
// ---------------------------------------------------------------------------

/// What a run came to: equal for two runs of one seed.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub steps: u64,
    pub head: Checksum256,
    pub irreversible: u32,
    pub virtual_seconds: u64,
    pub byzantine_messages: u64,
    pub restarts_behind: u32,
}

const NAMES: [&str; 11] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"];

fn set_latency(sim: &mut Sim, latency: Duration, jitter: Duration) {
    sim.default_latency = latency;
    sim.default_jitter = jitter;
    for link in &mut sim.links {
        if link.ends.iter().all(|(end, _)| matches!(end, End::Node(_))) {
            link.latency = latency;
            link.jitter = jitter;
        }
    }
}

pub fn run(seed: u64, kind: Kind) -> Outcome {
    let mut sim = Sim::new(seed);
    let mut rng = Rng::new(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x1234_5678);
    note(format!("fuzz seed {seed} kind {}", kind_name(kind)));

    // ---- the producers ----
    // `byzantine`: the names that are played by the test. `change`: the
    // producers a `Joint` run changes to.
    let (start, byzantine_names, change): (ConsensusData, Vec<&str>, Option<ConsensusData>) =
        match kind {
            Kind::Cft => (cft(&NAMES[..*rng.pick(&[3usize, 3, 5])]), Vec::new(), None),
            Kind::Bft => {
                let n = *rng.pick(&[4usize, 4, 4, 7]);
                let f = (n - 1) / 3;
                let faulty = 1 + rng.below(f as u64) as usize;
                (bft(&NAMES[..n]), NAMES[n - faulty..n].to_vec(), None)
            }
            Kind::Forgetful => (bft(&NAMES[..4]), Vec::new(), None),
            Kind::TooManyByzantine => (bft(&NAMES[..4]), NAMES[2..4].to_vec(), None),
            Kind::Joint => match rng.below(7) {
                // (d, where there is one, is byzantine: every BFT set it is in
                // tolerates one; it is in no CFT set)
                0 => (
                    bft(&["a", "b", "c", "d"]),
                    vec!["d"],
                    Some(bft(&["a", "b", "c", "d", "e", "f", "g"])),
                ),
                1 => (
                    bft(&["a", "b", "c", "d"]),
                    vec!["d"],
                    Some(bft(&["a", "b", "c", "e"])),
                ),
                2 => (
                    bft(&["a", "b", "c", "d"]),
                    vec!["d"],
                    Some(cft(&["a", "b", "c"])),
                ),
                3 => (
                    bft(&["a", "b", "c", "d"]),
                    vec!["d"],
                    Some(bft(&["b", "c", "d", "e"])),
                ),
                4 => (
                    cft(&["a", "b", "c"]),
                    Vec::new(),
                    Some(bft(&["a", "b", "c", "e"])),
                ),
                5 => (
                    cft(&["a", "b", "c"]),
                    Vec::new(),
                    Some(cft(&["a", "b", "e", "f", "g"])),
                ),
                _ => (
                    cft(&["a", "b", "c"]),
                    Vec::new(),
                    Some(cft(&["c", "e", "f"])),
                ),
            },
        };
    let is_byzantine = |name: AccountNumber| byzantine_names.iter().any(|b| account(b) == name);
    for name in producer_names(&start) {
        if !is_byzantine(name) {
            sim.add(&name.to_string());
        }
    }
    sim.connect_all();
    sim.boot(0, &start);
    let root = sim.nodes[0].head_arg();
    let mut byzantine: Vec<Byzantine> = byzantine_names
        .iter()
        .map(|name| Byzantine::new(&mut sim, name, &start, root.clone()))
        .collect();
    if kind == Kind::TooManyByzantine {
        let names: Vec<String> = byzantine.iter().map(|b| b.name.clone()).collect();
        for b in &mut byzantine {
            b.allies = names
                .iter()
                .filter(|name| **name != b.name)
                .cloned()
                .collect();
        }
    }
    for b in &byzantine {
        b.connect(&mut sim);
    }
    let forgetful = (kind == Kind::Forgetful).then(|| rng.below(4) as usize);
    sim.run_for(secs(3 + rng.below(5)));

    // ---- chaos ----
    let chaos_end = sim.now() + secs(60 + rng.below(120));
    let mut next_event = sim.now() + millis(rng.below(8000));
    let mut change_at = change.as_ref().map(|_| sim.now() + secs(rng.below(40)));
    while sim.now() < chaos_end {
        sim.run_for(millis(rng.below(900)));
        for b in &mut byzantine {
            b.connect(&mut sim);
            b.listen(&mut sim);
            if rng.chance(0.6) {
                for _ in 0..1 + rng.below(3) {
                    b.act(&mut sim, &mut rng);
                }
            }
        }
        sim.settle();
        // The change of the producers, as soon as somebody is building a
        // block.
        if change_at.is_some_and(|at| sim.now() >= at) {
            if let Some(producing) = sim.producing() {
                let change = change.as_ref().expect("a change");
                let pending = sim
                    .node(producing)
                    .chain
                    .get_head_state()
                    .next_producers
                    .is_some();
                if !pending {
                    note("the producers are changed");
                    sim.set_producers(producing, change);
                    for name in producer_names(change) {
                        if !is_byzantine(name) && sim.index_of(name).is_none() {
                            let index = sim.add(&name.to_string());
                            // (connected to somebody at least)
                            sim.connect(index, producing);
                        }
                    }
                    for b in &mut byzantine {
                        // the views of the new set too
                        let mut all = producer_names(change);
                        all.sort();
                        if all.contains(&b.me()) {
                            b.producers = all;
                        }
                    }
                    change_at = None;
                }
            }
        }
        if sim.now() >= next_event {
            next_event = sim.now() + millis(2000 + rng.below(12000));
            match rng.below(10) {
                0 | 1 => sim.partition_subset(0.6),
                2 => sim.partition_split(),
                3 | 4 => sim.connect_all(),
                5 | 6 => {
                    let latency = millis(*rng.pick(&[0, 20, 150, 400, 900, 1500]));
                    let jitter = millis(*rng.pick(&[0, 0, 50, 300, 1200]));
                    note(format!("latency {latency:?} jitter {jitter:?}"));
                    set_latency(&mut sim, latency, jitter);
                }
                7 | 8 => {
                    // kill a node (the forgetful one, if there is one,
                    // more often than the others)
                    let up: Vec<usize> = (0..sim.nodes.len())
                        .filter(|&i| sim.nodes[i].up())
                        .collect();
                    if up.len() > 1 {
                        let victim = match forgetful {
                            Some(f) if sim.nodes[f].up() && rng.chance(0.6) => f,
                            _ => *rng.pick(&up),
                        };
                        sim.crash(victim);
                    }
                }
                _ => {
                    let down: Vec<usize> = (0..sim.nodes.len())
                        .filter(|&i| sim.nodes[i].node.is_none())
                        .collect();
                    if !down.is_empty() {
                        let index = *rng.pick(&down);
                        let record = if forgetful == Some(index) {
                            Record::LostSkipsWait
                        } else {
                            Record::Kept
                        };
                        sim.restart(index, record);
                        // with the links of the partition there is, or none
                        if rng.chance(0.7) {
                            let up: Vec<usize> = (0..sim.nodes.len())
                                .filter(|&i| i != index && sim.nodes[i].up())
                                .collect();
                            if !up.is_empty() {
                                let peer = *rng.pick(&up);
                                sim.connect(index, peer);
                            }
                        }
                    }
                }
            }
        }
        for i in 0..sim.nodes.len() {
            if sim.nodes[i].failed && !sim.nodes[i].faulty {
                let name = sim.nodes[i].name;
                sim.fail(format!(
                    "{name} stopped on a consensus failure with no more than f faulty producers"
                ));
            }
        }
    }

    // ---- the network behaves ----
    note("the network behaves from here");
    for index in 0..sim.nodes.len() {
        if sim.nodes[index].node.is_none() {
            let record = if forgetful == Some(index) {
                Record::LostSkipsWait
            } else {
                Record::Kept
            };
            sim.restart(index, record);
        }
    }
    set_latency(&mut sim, millis(rng.below(200)), Duration::ZERO);
    sim.connect_all();
    // (a change that never got into a block is not made now)
    // Liveness: the chain advances, on every node. The bound is generous:
    // the view timeout has grown by half for every view that failed.
    sim.assert_progress(secs(1200), 3);
    set_latency(&mut sim, Duration::ZERO, Duration::ZERO);
    sim.connect_all();
    sim.run_for(secs(30));
    sim.assert_progress(secs(300), 3);
    sim.assert_one_head();
    for i in 0..sim.nodes.len() {
        if sim.nodes[i].failed && !sim.nodes[i].faulty {
            let name = sim.nodes[i].name;
            sim.fail(format!(
                "{name} stopped on a consensus failure with no more than f faulty producers"
            ));
        }
    }
    let mut sent = 0;
    for b in &byzantine {
        sent += b.sent.values().sum::<u64>();
        note(format!("{} sent {:?}", b.name, b.sent));
    }
    Outcome {
        steps: sim.steps,
        head: sim.nodes[0].head_id(),
        irreversible: sim.max_commit(),
        virtual_seconds: sim.now().as_secs(),
        byzantine_messages: sent,
        restarts_behind: sim.nodes.iter().map(|n| n.restarts_behind).sum(),
    }
}

/// Runs the seeds and reports every one that failed.
fn run_seeds(seeds: impl Iterator<Item = u64>, kinds: &[Kind]) {
    let mut failures: Vec<String> = Vec::new();
    let mut runs = 0u64;
    let mut messages = 0u64;
    for seed in seeds {
        for &kind in kinds {
            runs += 1;
            match std::panic::catch_unwind(|| run(seed, kind)) {
                Ok(outcome) => {
                    messages += outcome.byzantine_messages;
                    if std::env::var_os("SIM_FUZZ_VERBOSE").is_some() {
                        eprintln!("seed {seed} {}: {outcome:?}", kind_name(kind));
                    }
                }
                Err(panic) => {
                    let text = panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    let first = text.lines().next().unwrap_or("").to_string();
                    eprintln!(
                        "FAILED: SIM_FUZZ_SEED={seed} SIM_FUZZ_KIND={}: {first}",
                        kind_name(kind)
                    );
                    failures.push(format!(
                        "SIM_FUZZ_SEED={seed} SIM_FUZZ_KIND={}: {first}",
                        kind_name(kind)
                    ));
                }
            }
        }
    }
    eprintln!(
        "fuzz: {runs} runs, {messages} messages of byzantine producers, {} failures",
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {runs} runs failed. Run one again with\n  SIM_FUZZ_SEED=<seed> SIM_FUZZ_KIND=<kind> SIM_LOG=1 cargo test -p psinode --test consensus_sim fuzz_one_seed -- --ignored --nocapture\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The seeds every run of the tests takes.
#[test]
fn fuzz_cft() {
    run_seeds(1..=6, &[Kind::Cft]);
}

#[test]
fn fuzz_bft_with_byzantine_producers() {
    run_seeds(1..=10, &[Kind::Bft]);
}

#[test]
fn fuzz_bft_with_a_forgetful_producer() {
    run_seeds(1..=6, &[Kind::Forgetful]);
}

#[test]
fn fuzz_a_change_of_the_producers() {
    run_seeds(1..=8, &[Kind::Joint]);
}

/// The safety check is real: with two byzantine producers of four (one
/// more than the protocol tolerates) the same fuzzer, with the same
/// mutations, makes two honest nodes take different blocks as irreversible,
/// and the harness says so. (Which seeds do is a property of the fuzzer as
/// it is; when it changes, the range may have to.)
#[test]
fn fuzz_sees_the_fork_that_too_many_byzantine_producers_make() {
    let mut seen = Vec::new();
    let mut other = Vec::new();
    for seed in 1..=40u64 {
        if let Err(panic) = std::panic::catch_unwind(|| run(seed, Kind::TooManyByzantine)) {
            let text = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            let first = text.lines().next().unwrap_or("").to_string();
            if first.starts_with("SAFETY") {
                seen.push(seed);
            } else {
                other.push(format!("{seed}: {first}"));
            }
        }
    }
    eprintln!(
        "too many byzantine producers: a fork seen with seeds {seen:?}; other failures: {other:#?}"
    );
    assert!(!seen.is_empty(), "no seed of 40 made the chain fork: the check, or the byzantine producer, has lost its teeth");
}

/// The fuzzer has teeth within f, too: with the node's BFT quorum weakened
/// to f+1 (`psinode_native::clock::mutation`, feature `consensus-mutations`,
/// which no node is built with), the ordinary runs with ONE byzantine
/// producer, the seeds of `fuzz_bft_with_byzantine_producers`, end in two
/// irreversible blocks at one height.
///
/// `cargo test -p psinode --features consensus-mutations --test consensus_sim weakened`
#[cfg(feature = "consensus-mutations")]
#[test]
fn the_default_seeds_see_a_weakened_quorum() {
    psinode_native::clock::mutation::set_weak_quorum(true);
    let mut seen = Vec::new();
    let mut other = Vec::new();
    for seed in 1..=10u64 {
        if let Err(panic) = std::panic::catch_unwind(|| run(seed, Kind::Bft)) {
            let text = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            let first = text.lines().next().unwrap_or("").to_string();
            if first.starts_with("SAFETY") {
                seen.push(seed);
            } else {
                other.push(format!("{seed}: {first}"));
            }
        }
    }
    psinode_native::clock::mutation::set_weak_quorum(false);
    eprintln!("weak quorum: a fork seen with seeds {seen:?}; other failures: {other:?}");
    assert!(
        !seen.is_empty(),
        "none of the default seeds saw the chain fork with a quorum of f+1"
    );
}

/// A run is a function of its seed.
#[test]
fn fuzz_is_reproducible() {
    for kind in KINDS {
        assert_eq!(run(77, kind), run(77, kind), "{}", kind_name(kind));
    }
}

/// The long run: `SIM_FUZZ_SEEDS=<count>` seeds (default 200) from
/// `SIM_FUZZ_FIRST` (default 1000), every kind, or `SIM_FUZZ_KIND` alone.
#[test]
#[ignore]
fn fuzz_many_seeds() {
    let count: u64 = std::env::var("SIM_FUZZ_SEEDS").map_or(200, |text| {
        text.parse().expect("SIM_FUZZ_SEEDS is a number")
    });
    let first: u64 = std::env::var("SIM_FUZZ_FIRST").map_or(1000, |text| {
        text.parse().expect("SIM_FUZZ_FIRST is a number")
    });
    let kinds: Vec<Kind> = match std::env::var("SIM_FUZZ_KIND") {
        Ok(name) => vec![kind_named(&name)],
        Err(_) => KINDS.to_vec(),
    };
    run_seeds(first..first + count, &kinds);
}

/// One seed, to look at a failure: `SIM_FUZZ_SEED`, `SIM_FUZZ_KIND`.
#[test]
#[ignore]
fn fuzz_one_seed() {
    let seed: u64 = std::env::var("SIM_FUZZ_SEED")
        .expect("SIM_FUZZ_SEED")
        .parse()
        .expect("SIM_FUZZ_SEED is a number");
    let kind = kind_named(&std::env::var("SIM_FUZZ_KIND").expect("SIM_FUZZ_KIND"));
    let outcome = run(seed, kind);
    eprintln!("{outcome:?}");
}
