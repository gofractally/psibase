//! Only evidence binding, committee progression and bounded root storage execute
//! sequentially. BLS, SSZ, RLP and MPT are verified by the validator (ethrelay+255) first.
use ethrelay_core as eth;
use psibase::*;

/// WHAT THE RELAY SAYS AS IT CHANGES: its UI events (kind 56), which a
/// client follows instead of reading the relay again
/// (gofractally/psibase#2583). The relay's own client plugin
/// (../client-plugin) keeps what these say and answers whoever shows it.
pub mod ui {
    use psio::pssz::{BoundedList, BoundedString};

    /// The bytes of a 32-byte hash as text: 64 lower-case hex digits, as
    /// the relay's rows hold a hash.
    pub const HASH: usize = 64;
    /// The most bytes of the sentence that says why the relay stopped.
    pub const MAX_REASON: usize = 160;
    /// The most bytes of a `State`'s data, of a `Header`'s and of a
    /// `Forks`': every text at its bound, and sixteen forks. (A test packs
    /// all three; an event's data may be 2,048 bytes.)
    pub const MAX_STATE_DATA: usize = 345;
    pub const MAX_HEADER_DATA: usize = 74;
    pub const MAX_FORKS_DATA: usize = 276;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum RelayUi {
        /// THE RELAY IS NOW THIS, WHOLE: it was set up (`init`), finality
        /// moved on (`update`), it holds one header more (`update`,
        /// `backfill`: `kept`), or it STOPPED (`update` was shown two
        /// finalities for one slot, or two next committees: `paused`, and
        /// why; nothing starts it again). To everybody. At most one for
        /// an action, after the action's `Header`, and none when nothing
        /// here changed (a proof sent again).
        ///
        /// `network`: which Ethereum network, by its genesis validators
        /// root. `slot`, `root`: the finalized beacon block, its slot and
        /// its root. `time`: that slot's time (seconds since 1970, as all
        /// times here). `period`: the sync-committee period the relay is
        /// in. `kept` of at most `capacity` execution headers are held;
        /// with `capacity` held, each one taken puts the oldest taken out.
        /// `stale_at`: from this time of the chain's clock on, `check` and
        /// `assertLive` fail until finality moves on. `expires_at`: from
        /// this time on no `update` is taken (the finalized block is too
        /// old to trust what follows it).
        #[bit(0)]
        State {
            network: BoundedString<HASH>,
            slot: u64,
            root: BoundedString<HASH>,
            time: u64,
            period: u64,
            kept: u32,
            capacity: u32,
            stale_at: u64,
            expires_at: u64,
            paused: bool,
            reason: BoundedString<MAX_REASON>,
        },
        /// THE RELAY NOW HOLDS THIS EXECUTION HEADER: the block `number`
        /// with the hash `hash`. It was proven final (`init`, `update`),
        /// or it is the parent of a header the relay held (`backfill`). To
        /// everybody, one for each header taken (an action takes at most
        /// one), before the action's `State`. None for a header the relay
        /// holds already. It is the newest taken: a reader puts it first.
        #[bit(1)]
        Header {
            number: u64,
            hash: BoundedString<HASH>,
        },
        /// THE RELAY'S FORK SCHEDULE IS NOW THIS, WHOLE: its own account
        /// changed the forks still ahead (`setForks`). To everybody, one
        /// for a call that changes the schedule, and none for a call that
        /// leaves it as it was (the same list said again).
        ///
        /// `network_hash`: the hash of the network with this schedule, its
        /// 32 bytes (the relay's row, `State` and a proof write the same
        /// hash as 64 hex digits). Every `update` proof names the hash it
        /// was made under, and from here on the relay takes only one that
        /// names this. `forks`: every
        /// fork of the schedule in its order, those that have begun and
        /// those still ahead.
        ///
        /// NOTHING IN THIS TREE READS IT YET. `State` does not say the
        /// schedule, the query service does not answer it and the relay's
        /// client plugin shows none, so the plugin lets it pass. It is said
        /// so that no change of the relay's row is silent: whoever follows
        /// the relay's events can know that proofs made under the schedule
        /// as it was are no longer taken.
        #[bit(2)]
        Forks {
            network_hash: [u8; 32],
            forks: BoundedList<crate::Fork, { crate::MAX_FORKS }>,
        },
    }
}
use ui::RelayUi;

/// The relay as a page shows it: what [`ui::RelayUi::State`] says, and
/// what `shown` answers the relay's query service.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Shown {
    /// Which Ethereum network: its genesis validators root.
    pub network: String,
    /// The finalized beacon block: its slot, its root, its slot's time.
    pub slot: u64,
    pub root: String,
    pub time: u64,
    pub period: u64,
    /// How many execution headers are held, and the most that are.
    pub kept: u32,
    pub capacity: u32,
    pub stale_at: u64,
    pub expires_at: u64,
    pub paused: bool,
    pub reason: String,
}

/// The most headers `shownHeaders` answers.
pub const MAX_SHOWN_HEADERS: u32 = 100;

/// The most forks a schedule has, so the most `setForks` takes and
/// [`ui::RelayUi::Forks`] says.
pub const MAX_FORKS: usize = 16;

/// WHERE A FORK PUTS WHAT THE RELAY'S PROOFS POINT AT
/// (`ethrelay_core::Layout`): Deneb's places are Deneb's; Electra's serve
/// Electra and Fulu; Gloas's serve Gloas.
///
/// Its number in PSSZ; its name in JSON (`"deneb"`, `"electra"`,
/// `"gloas"`). Any other number is no value of this type: an action that
/// is sent one is refused before it runs.
#[repr(u8)]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[serde(rename_all = "camelCase")]
pub enum ForkLayout {
    Deneb = 0,
    Electra = 1,
    Gloas = 2,
}

/// A FORK, TYPED, as `setForks` takes it and [`ui::RelayUi::Forks`] says
/// it: the epoch it begins at, the four bytes of the version validators
/// sign under from then on, and its layout. (The relay's row keeps the
/// schedule as text, `ethrelay_core::Fork`; the two are turned into each
/// other here and nowhere else.)
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Fork {
    pub epoch: u64,
    pub version: [u8; 4],
    pub layout: ForkLayout,
}
impl From<&Fork> for eth::Fork {
    /// The version's text is written by the core's one writer of it
    /// (`Fork::new`): no text of a version is made here.
    fn from(f: &Fork) -> Self {
        Self::new(
            f.epoch,
            f.version,
            match f.layout {
                ForkLayout::Deneb => eth::Layout::Deneb,
                ForkLayout::Electra => eth::Layout::Electra,
                ForkLayout::Gloas => eth::Layout::Gloas,
            },
        )
    }
}
impl From<&eth::Fork> for Fork {
    /// Of a fork of a schedule `validate` took: its version is four bytes
    /// written the one way.
    fn from(f: &eth::Fork) -> Self {
        Self {
            epoch: f.epoch,
            version: must(eth::plain(&f.version)),
            layout: match f.layout {
                eth::Layout::Deneb => ForkLayout::Deneb,
                eth::Layout::Electra => ForkLayout::Electra,
                eth::Layout::Gloas => ForkLayout::Gloas,
            },
        }
    }
}

/// An execution header the relay holds as a page lists it: what
/// [`ui::RelayUi::Header`] says, and what `shownHeaders` answers.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ShownHeader {
    pub number: u64,
    pub hash: String,
}

#[psibase::service_tables]
pub mod tables {
    use super::*;
    #[table(name = "RelayTable", index = 0)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Relay {
        pub network: String,
        pub network_hash: String,
        pub checkpoint: String,
        pub period: u64,
        pub current: String,
        pub next: Option<String>,
        pub finalized_slot: u64,
        pub finalized_root: String,
        pub trust_slots: u64,
        pub live_slots: u64,
        pub history_limit: u32,
        pub history_sequence: u64,
        pub paused: bool,
        pub reason: String,
    }
    impl Relay {
        #[primary_key]
        fn pk(&self) {}
    }
    #[table(name = "HeaderTable", index = 1)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Header {
        #[primary_key]
        pub hash: String,
        pub parent: String,
        pub number: u64,
        pub state_root: String,
        pub receipts_root: String,
    }
    #[table(name = "RingTable", index = 2)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Ring {
        #[primary_key]
        pub index: u32,
        pub hash: String,
    }
}
pub use tables::*;
pub fn must<T>(r: eth::Result<T>) -> T {
    r.unwrap_or_else(|e| abort_message(&e))
}
pub fn config() -> Relay {
    RelayTable::read()
        .get_index_pk()
        .get(&())
        .expect("Ethereum relay not initialized")
}
pub fn now() -> u64 {
    psibase::services::transact::Wrapper::call()
        .currentBlock()
        .time
        .floor::<psibase::psio::time::Seconds>()
        .ticks() as u64
}
fn slot(c: &Relay) -> u64 {
    let n: eth::Network = serde_json::from_str(&c.network).unwrap();
    must(n.slot(now()))
}
pub fn live() -> Relay {
    let c = config();
    assert!(!c.paused, "Ethereum relay paused");
    assert!(
        slot(&c).saturating_sub(c.finalized_slot) <= c.live_slots,
        "Ethereum finality is stale"
    );
    c
}
/// The time of a slot of the relay's network (seconds since 1970).
fn time_of(n: &eth::Network, slot: u64) -> u64 {
    n.genesis_time.saturating_add(slot.saturating_mul(12))
}
/// How many headers are held.
fn kept(c: &Relay) -> u32 {
    c.history_sequence.min(u64::from(c.history_limit)) as u32
}
/// The relay as a page shows it.
pub fn shown(c: &Relay) -> Shown {
    let n: eth::Network = serde_json::from_str(&c.network).unwrap();
    // (The first time of the chain's clock whose slot is more than
    // `slots` after the finalized one: where `live` and `update` refuse.)
    let after = |slots: u64| time_of(&n, c.finalized_slot.saturating_add(slots).saturating_add(1));
    Shown {
        // (As the relay's hashes are written, however the configuration
        // wrote it.)
        network: eth::bytes::<32>(&n.genesis_root)
            .map(eth::hex)
            .unwrap_or_default(),
        slot: c.finalized_slot,
        root: c.finalized_root.clone(),
        time: time_of(&n, c.finalized_slot),
        period: c.period,
        kept: kept(c),
        capacity: c.history_limit,
        stale_at: after(c.live_slots),
        expires_at: after(c.trust_slots),
        paused: c.paused,
        reason: c.reason.clone(),
    }
}
/// A text as an event says it. One that is over its bound stops the
/// action: an event never says less than the relay holds. (No test makes
/// one: every text said here is a hash the relay wrote, 64 hex digits, or
/// one of its own fixed sentences for why it stopped.)
fn said<const N: usize>(text: &str) -> psio::pssz::BoundedString<N> {
    psio::pssz::BoundedString::try_from_string(text.to_string())
        .unwrap_or_else(|_| abort_message("Ethereum relay event text over its bound"))
}
/// Says the relay as it is now, to everybody.
fn say_state(c: &Relay) {
    let s = shown(c);
    RelayUi::State {
        network: said(&s.network),
        slot: s.slot,
        root: said(&s.root),
        time: s.time,
        period: s.period,
        kept: s.kept,
        capacity: s.capacity,
        stale_at: s.stale_at,
        expires_at: s.expires_at,
        paused: s.paused,
        reason: said(&s.reason),
    }
    .emit_public();
}
/// Says the relay's fork schedule as it is now, to everybody.
fn say_forks(network_hash: &str, network: &eth::Network) {
    RelayUi::Forks {
        network_hash: must(eth::plain(network_hash)),
        forks: psio::pssz::BoundedList(network.forks.iter().map(Fork::from).collect()),
    }
    .emit_public();
}
/// What of the relay's row an action can change that a page shows. (The
/// network's genesis root, the capacity and the two windows are set once,
/// by `init`. `setForks` changes the forks still ahead, which no page
/// shows and `State` does not say: `Forks` says them.)
type Seen = (u64, String, u64, u32, bool, String);
fn seen(c: &Relay) -> Seen {
    (
        c.finalized_slot,
        c.finalized_root.clone(),
        c.period,
        kept(c),
        c.paused,
        c.reason.clone(),
    )
}
/// Keeps the relay's row as an action left it, and says the relay if what
/// a page shows of it changed.
fn keep(before: &Seen, c: &Relay) {
    RelayTable::read_write().put(c).unwrap();
    if *before != seen(c) {
        say_state(c);
    }
}
/// Proofs establish this commitment before objective execution. A proof may be
/// replayed as evidence; application state still controls whether facts apply.
/// The validator's account: this account's sub-account 255.
pub fn validator() -> AccountNumber {
    AccountNumber::from_exact(eth::VALIDATOR).unwrap()
}
pub fn evidence(fact_json: &str) -> eth::Fact {
    assert!(fact_json.len() <= 32768, "Ethereum fact size limit");
    let fact: eth::Fact = serde_json::from_str(fact_json).expect("Invalid Ethereum fact");
    let expected = fact.commitment();
    let trx = psibase::services::transact::Wrapper::call().getTransaction();
    assert!(
        trx.claims
            .iter()
            .any(|c| c.service == validator() && c.rawData.as_slice() == expected),
        "Missing verified Ethereum evidence claim"
    );
    fact
}
fn remember(c: &mut Relay, e: &eth::ExecutionFact) {
    let h = Header {
        hash: e.block_hash.clone(),
        parent: e.parent_hash.clone(),
        number: e.block_number,
        state_root: e.state_root.clone(),
        receipts_root: e.receipts_root.clone(),
    };
    if let Some(old) = HeaderTable::read().get_index_pk().get(&h.hash) {
        assert_eq!(
            serde_json::to_string(&old).unwrap(),
            serde_json::to_string(&h).unwrap(),
            "Conflicting Ethereum header"
        );
        return;
    }
    let index = (c.history_sequence % u64::from(c.history_limit)) as u32;
    if let Some(old) = RingTable::read().get_index_pk().get(&index) {
        if let Some(h) = HeaderTable::read().get_index_pk().get(&old.hash) {
            HeaderTable::read_write().remove(&h);
        }
    }
    HeaderTable::read_write().put(&h).unwrap();
    RelayUi::Header {
        number: h.number,
        hash: said(&h.hash),
    }
    .emit_public();
    RingTable::read_write()
        .put(&Ring {
            index,
            hash: h.hash,
        })
        .unwrap();
    c.history_sequence = c
        .history_sequence
        .checked_add(1)
        .expect("History sequence exhausted");
}
fn freeze(mut c: Relay, message: &str) {
    c.paused = true;
    c.reason = message.into();
    RelayTable::read_write().put(&c).unwrap();
    say_state(&c);
}
#[psibase::service(name = "ethrelay", tables = "tables", ui_events = "crate::ui::RelayUi")]
#[allow(non_snake_case)]
pub mod service {
    use super::*;
    #[action]
    fn init(
        network_json: String,
        checkpoint: String,
        fact_json: String,
        history_limit: u32,
        trust_slots: u64,
        live_slots: u64,
    ) {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Ethereum relay initialization authority"
        );
        assert!(
            RelayTable::read().get_index_pk().get(&()).is_none(),
            "Ethereum relay already initialized"
        );
        assert!(network_json.len() <= 8192, "Network configuration limit");
        let network: eth::Network =
            serde_json::from_str(&network_json).expect("Invalid Ethereum network");
        must(network.validate());
        let checkpoint = eth::hex(must(eth::bytes::<32>(&checkpoint)));
        let eth::Fact::Bootstrap(f) = evidence(&fact_json) else {
            panic!("Bootstrap evidence required")
        };
        assert_eq!(f.network, network.root(), "Bootstrap network mismatch");
        assert_eq!(f.beacon, checkpoint, "Untrusted Ethereum checkpoint");
        assert!(
            (16..=8192).contains(&history_limit)
                && live_slots > 0
                && live_slots <= trust_slots
                && (8192..=57344).contains(&trust_slots),
            "Ethereum resource/trust policy range"
        );
        let current_slot = must(network.slot(now()));
        assert!(
            f.slot <= current_slot && current_slot - f.slot <= live_slots,
            "Bootstrap checkpoint must be recent"
        );
        let mut c = Relay {
            network: serde_json::to_string(&network).unwrap(),
            network_hash: f.network,
            checkpoint,
            period: f.slot / eth::PERIOD,
            current: f.committee,
            next: None,
            finalized_slot: f.slot,
            finalized_root: f.beacon,
            trust_slots,
            live_slots,
            history_limit,
            history_sequence: 0,
            paused: false,
            reason: String::new(),
        };
        remember(&mut c, &f.execution);
        RelayTable::read_write().put(&c).unwrap();
        say_state(&c);
    }
    /// SETS THE FORKS STILL AHEAD. Ethereum changes its rules at set
    /// moments (forks), and the relay takes proofs after one only if its
    /// schedule names it. Only the relay's own account sends this.
    ///
    /// `begun`: how many forks of the relay's schedule the caller holds to
    /// have begun. The relay counts its own by the chain's clock (a fork
    /// has begun from its first slot on) and refuses when the two differ
    /// ("Forks that have begun: 2, not 1"). Without it a caller whose
    /// action lands a slot late would be answered as if its list had done
    /// what it meant: a list that leaves out a fork that has just begun
    /// takes nothing back, and one that names it at a later epoch adds a
    /// second fork after it.
    ///
    /// `forks`: at most sixteen forks, typed ([`Fork`]): a longer list, a
    /// version that is not four bytes and a layout the relay does not know
    /// are no values of the argument's type, and such an action is refused
    /// before it runs. Each fork begins after the slot of the chain's
    /// clock. The schedule becomes: every fork that has begun, as it is;
    /// then this list. So it adds a fork, changes one that has not begun,
    /// or (a list without it) takes one back. A fork that has begun, the
    /// genesis root and the genesis time are never changed: nothing here
    /// names them. The schedule that results is one `init` would take
    /// (`Network::validate`): at least one fork and at most sixteen with
    /// those that have begun, the epochs rising, no layout put back.
    ///
    /// The relay never takes a proof of a slot after the clock's, so no
    /// proof it took was read by a fork this changes. The schedule is part
    /// of the network's hash, which every `update` proof names: one made
    /// under the schedule as it was is refused from here on ("network
    /// mismatch") and is made again under the new one.
    ///
    /// A RELAY THAT STOPPED, or whose finalized block is too old for an
    /// `update`, is told all the same: this reads no proof and moves no
    /// finality, and it starts nothing again.
    ///
    /// A schedule that changed is said, whole, to everybody
    /// ([`ui::RelayUi::Forks`]); the same list said again changes nothing
    /// and says nothing. The schedule is read with `getState` (`network`,
    /// `network_hash`).
    #[action]
    fn setForks(begun: u32, forks: psio::pssz::BoundedList<crate::Fork, { crate::MAX_FORKS }>) {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Ethereum relay fork schedule authority"
        );
        let mut c = config();
        let ahead: Vec<eth::Fork> = forks.0.iter().map(eth::Fork::from).collect();
        let network: eth::Network = serde_json::from_str(&c.network).unwrap();
        let network =
            must(network.with_forks_ahead(must(network.slot(now())), begun as usize, ahead));
        let network_hash = network.root();
        if network_hash == c.network_hash {
            return;
        }
        c.network = serde_json::to_string(&network).unwrap();
        c.network_hash = network_hash;
        RelayTable::read_write().put(&c).unwrap();
        say_forks(&c.network_hash, &network);
    }
    #[action]
    fn update(fact_json: String) {
        let mut c = config();
        assert!(!c.paused, "Ethereum relay paused");
        let before = seen(&c);
        let current_slot = slot(&c);
        assert!(
            current_slot.saturating_sub(c.finalized_slot) <= c.trust_slots,
            "Ethereum trust checkpoint expired"
        );
        let eth::Fact::Update(f) = evidence(&fact_json) else {
            panic!("Finality evidence required")
        };
        assert_eq!(
            f.network, c.network_hash,
            "Ethereum update network mismatch"
        );
        assert!(
            f.signature_slot <= current_slot
                && f.signature_slot > f.attested_slot
                && f.attested_slot >= f.finalized_slot,
            "Ethereum update slot order"
        );
        let signature_period = f.signature_slot / eth::PERIOD;
        let final_period = f.finalized_slot / eth::PERIOD;
        let attested_period = f.attested_slot / eth::PERIOD;
        let expected = if signature_period == c.period {
            Some(&c.current)
        } else if signature_period == c.period + 1 {
            c.next.as_ref()
        } else {
            None
        };
        assert_eq!(
            expected,
            Some(&f.committee),
            "Unauthenticated signing committee or skipped period"
        );
        assert!(
            f.finalized_slot >= c.finalized_slot && final_period <= c.period + 1,
            "Ethereum finalized slot regression/skip"
        );
        if f.finalized_slot == c.finalized_slot && f.finalized_root != c.finalized_root {
            freeze(c, "Conflicting signed Ethereum finality");
            return;
        }
        if attested_period == c.period {
            if let Some(next) = &f.next_committee {
                if let Some(old) = &c.next {
                    if old != next {
                        freeze(c, "Conflicting next Ethereum committee");
                        return;
                    }
                } else {
                    c.next = Some(next.clone());
                }
            }
        }
        if final_period == c.period + 1 {
            c.current = c.next.take().expect("Unknown next Ethereum committee");
            c.period = final_period;
            if attested_period == final_period {
                c.next = f.next_committee.clone();
            }
        }
        c.finalized_slot = f.finalized_slot;
        c.finalized_root = f.finalized_root;
        remember(&mut c, &f.execution);
        keep(&before, &c);
    }
    #[action]
    fn backfill(child: String, fact_json: String) {
        let mut c = live();
        let before = seen(&c);
        let child = HeaderTable::read()
            .get_index_pk()
            .get(&child)
            .expect("Unknown authenticated child header");
        let eth::Fact::Header(f) = evidence(&fact_json) else {
            panic!("Execution header evidence required")
        };
        assert_eq!(child.parent, f.block_hash, "Execution ancestry mismatch");
        assert_eq!(
            f.block_number.checked_add(1),
            Some(child.number),
            "Execution block number mismatch"
        );
        remember(&mut c, &f);
        keep(&before, &c);
    }
    #[action]
    fn check(block: String) -> Header {
        let _ = live();
        HeaderTable::read()
            .get_index_pk()
            .get(&block)
            .expect("Ethereum header not retained; supply authenticated ancestry")
    }
    #[action]
    fn assertLive() -> Relay {
        live()
    }
    #[action]
    fn getState() -> Relay {
        config()
    }
    /// The relay's state, or none before it is set up. For another app's
    /// query service, which cannot open this service's tables: it asks.
    #[action]
    fn findState() -> Option<Relay> {
        RelayTable::read().get_index_pk().get(&())
    }
    /// A retained execution header by its block hash (64 lower-case hex
    /// digits), or none. It says nothing of whether the relay is live.
    #[action]
    fn findHeader(block: String) -> Option<Header> {
        HeaderTable::read().get_index_pk().get(&block)
    }
    /// The relay as a page shows it, or none before it is set up: what
    /// `RelayUi::State` says each time it changes. For the relay's own
    /// query service, which a client plugin reads once and then follows
    /// the events.
    #[action]
    fn shown() -> Option<Shown> {
        RelayTable::read()
            .get_index_pk()
            .get(&())
            .map(|c| super::shown(&c))
    }
    /// The execution headers the relay took last, as a page lists them,
    /// the newest taken first: at most `count`, and at most 100. What
    /// `RelayUi::Header` says of each as it is taken. For the relay's own
    /// query service.
    #[action]
    fn shownHeaders(count: u32) -> Vec<ShownHeader> {
        let Some(c) = RelayTable::read().get_index_pk().get(&()) else {
            return Vec::new();
        };
        // (The header taken as number `n` of all is at `n` modulo the
        // limit: the ring is walked back from the one taken last.)
        let limit = u64::from(c.history_limit);
        let held = c.history_sequence.min(limit);
        (0..held.min(u64::from(count.min(MAX_SHOWN_HEADERS))))
            .filter_map(|back| {
                let index = ((c.history_sequence - 1 - back) % limit) as u32;
                let hash = RingTable::read().get_index_pk().get(&index)?.hash;
                HeaderTable::read().get_index_pk().get(&hash)
            })
            .map(|h| ShownHeader {
                number: h.number,
                hash: h.hash,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
