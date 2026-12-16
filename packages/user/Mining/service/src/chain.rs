//! What the service reads of the chain, and the windows' rows.

use crate::tables::*;
use mining_core::{block_num, roll, Hash, Known, Rules, Target};
use psibase::{kv_get, status_key, DbId, KvHandle, KvMode, StatusRow, Table};

/// The block being made.
pub struct Now {
    pub chain_id: Hash,
    /// The number of the block being made.
    pub block: u32,
    /// The id of the block before it, and of the one before that.
    pub head: Hash,
    pub before_head: Hash,
}

pub fn now() -> Now {
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    let status = kv_get::<StatusRow, _>(&native, &status_key())
        .unwrap()
        .unwrap();
    let (head, before_head) = match &status.head {
        Some(head) => (head.blockId, head.header.previous),
        None => ([0u8; 32], [0u8; 32]),
    };
    Now {
        chain_id: status.chainId,
        block: status.current.blockNum,
        head,
        before_head,
    }
}

pub fn rules(state: &State) -> Rules {
    Rules {
        window_blocks: state.windowBlocks,
        freshness: state.freshness,
        proof_blocks: state.proofBlocks,
        easiest: state.easiest,
    }
}

/// THE ONE CHECK THAT A BLOCK ID IS A BLOCK OF THIS CHAIN (psi.md
/// PS-R2): the number of the block it is of, or nothing.
///
/// NOT WHAT THE BOOK ASKS ("a recent block": any), AND THE ONE PLACE TO
/// FINISH. Chain state that a service can read in a transaction holds
/// the whole id of two blocks only: the head (the status row's
/// `head.blockId`) and the one before it (the head's `previous`). The
/// transaction service keeps four bytes of each of the last 128 ids for
/// TAPOS, in a table of its own that no other service may read ("cannot
/// read from another service's prefix"); the block log, which has every
/// header, cannot be read in a transaction. Two blocks are not enough: a
/// proof is found, sent and applied later than that.
///
/// SO THE SERVICE KEEPS THE IDS ITSELF ([`note`]): whenever one of its
/// actions runs it may add the head's id to a short list, and a proof
/// commits to an id on that list (or to the head or the block before it,
/// which are checked against the status row). Every id is compared whole,
/// and each was the newest block of THIS history when it was noted: a
/// block of a fork not taken is not on the list of the fork that was.
/// What this costs: a commitment is to the newest NOTED block, not the
/// newest block; somebody sends `note` when no proof has for a while.
///
/// WHAT IS MISSING, to check any recent block and drop the list: a read,
/// usable in a transaction, of the id of block `n` for the last N blocks
/// (a host function, or a table of whole ids kept by the transaction
/// service that other services may read). Either is the node's or the
/// transaction service's to add.
pub fn recent_block(now: &Now, id: &Hash) -> Option<u32> {
    let known = *id == now.head || *id == now.before_head || noted().ids.contains(id);
    // (The head before the first block is 32 zero bytes: no block.)
    (known && *id != [0u8; 32]).then(|| block_num(id))
}

fn noted() -> Noted {
    NotedTable::read()
        .get_index_pk()
        .get(&())
        .unwrap_or_default()
}

/// Adds the head's id to the ids a proof may commit to, if the newest
/// there is at least `note_step` blocks older, and drops those past the
/// freshness limit. AT MOST ONE ID EACH `note_step` BLOCKS, whoever asks
/// and however often: the list cannot be made to forget an id that is
/// still fresh, and is never more than [`mining_core::NOTED_MOST`] long.
pub fn note(now: &Now, rules: &Rules) {
    let head = block_num(&now.head);
    if now.head == [0u8; 32] {
        return;
    }
    let mut list = noted();
    if list
        .ids
        .last()
        .is_some_and(|newest| head < block_num(newest) + rules.note_step())
    {
        return;
    }
    list.ids.retain(|id| rules.fresh(block_num(id), now.block));
    list.ids.push(now.head);
    NotedTable::new().put(&list).unwrap();
}

/// Drops, from the ids a proof may commit to, those past the freshness
/// limit of `rules` in the block being made. For a change of the limit:
/// see the service's `startFaucet`.
pub fn forget_stale(now: &Now, rules: &Rules) {
    let mut list = noted();
    let before = list.ids.len();
    list.ids.retain(|id| rules.fresh(block_num(id), now.block));
    if list.ids.len() != before {
        NotedTable::new().put(&list).unwrap();
    }
}

/// The newest block a proof may commit to now and be taken for the whole
/// of what is left of its freshness: the newest noted one that is fresh;
/// and whether another should be noted.
pub fn newest_noted(
    service: psibase::AccountNumber,
    now: &Now,
    rules: &Rules,
) -> (Option<Hash>, bool) {
    let list = NotedTable::with_service(service)
        .get_index_pk()
        .get(&())
        .unwrap_or_default();
    let newest = list
        .ids
        .last()
        .copied()
        .filter(|id| rules.fresh(block_num(id), now.block));
    let due = newest.is_none_or(|id| now.block.saturating_sub(block_num(&id)) > rules.note_due());
    (newest, due)
}

fn known(row: &Window) -> Known {
    Known {
        target: row.target,
        count: row.count,
    }
}

/// The service's tables: its own, or as another service reads them.
pub struct Rows {
    pub state: StateTable,
    pub windows: WindowTable,
    pub proofs: ProofTable,
}

impl Rows {
    pub fn own() -> Rows {
        Rows {
            state: StateTable::new(),
            windows: WindowTable::new(),
            proofs: ProofTable::new(),
        }
    }
    /// The service's own, to read only: for the actions that write nothing
    /// and may be called where nothing can be written (a query).
    pub fn read() -> Rows {
        Rows {
            state: StateTable::read(),
            windows: WindowTable::read(),
            proofs: ProofTable::read(),
        }
    }
    pub fn of(service: psibase::AccountNumber) -> Rows {
        Rows {
            state: StateTable::with_service(service),
            windows: WindowTable::with_service(service),
            proofs: ProofTable::with_service(service),
        }
    }
}

/// THE TARGETS OF THE TWO WINDOWS THAT CAN RECEIVE PROOFS in the block
/// being made: of the window before the block's, and of the block's.
/// From the rows, or computed past them where no action has been sent
/// since (`mining_core::roll`, a bounded loop). Writes nothing.
pub fn targets(rows: &Rows, state: &State, rules: &Rules, block: u32) -> (Option<Known>, Known) {
    let current = rules.window_of(block);
    let get = |w: u32| rows.windows.get_index_pk().get(&w).as_ref().map(known);
    let before = state.window.checked_sub(1).and_then(get);
    let at = get(state.window).unwrap();
    if current == state.window {
        return (before, at);
    }
    let (previous, newest) = roll(rules, before, at, current - state.window);
    (Some(previous), newest)
}

/// How many windows that have left the kept ones are looked at in one
/// action, at most.
const PRUNE_STEP: usize = 8;

/// BRINGS THE WINDOWS' ROWS UP TO THE BLOCK BEING MADE: afterwards the
/// block's window and the one before it have rows (the two that can
/// receive proofs). Answers the state as it then is.
///
/// Windows passed over with no action sent had no proof; their targets
/// are computed and not stored. At most `PRUNE_STEP` rows that are more
/// than `keep` windows behind are deleted, oldest first; one with a
/// proof not credited is left for `credit` to delete.
pub fn advance(mut state: State, rules: &Rules, block: u32) -> State {
    let current = rules.window_of(block);
    let last = state.window;
    if current == last {
        return state;
    }
    let rows = Rows::own();
    let (previous, newest) = targets(&rows, &state, rules, block);
    let open = |window: u32, target| {
        rows.windows
            .put(&Window {
                window,
                target,
                token: state.token,
                pot: state.pot,
                count: 0,
                paid: 0,
            })
            .unwrap();
        crate::Wrapper::emit()
            .history()
            .opened(window, target, state.token, state.pot);
    };
    if current - last > 1 {
        open(current - 1, previous.unwrap().target);
    }
    open(current, newest.target);
    let bound = current.saturating_sub(state.keep);
    let mut reached = bound;
    // (Taken out of the index before any is removed.)
    let old: Vec<Window> = rows
        .windows
        .get_index_pk()
        .range(state.pruned..bound)
        .take(PRUNE_STEP + 1)
        .collect();
    for (seen, row) in old.iter().enumerate() {
        if seen == PRUNE_STEP {
            reached = row.window;
            break;
        }
        if row.paid == row.count {
            rows.windows.remove(row);
        }
    }
    state.pruned = reached.max(state.pruned);
    state.window = current;
    rows.state.put(&state).unwrap();
    state
}

/// What `hashRate` answers.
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
pub struct Rate {
    /// Hashes per block of this chain, rounded down: a 256-bit number,
    /// most significant byte first.
    pub hashesPerBlock: Target,
    /// The window's target; 0 for a window with no proof whose target
    /// was never stored.
    pub target: Target,
    pub proofs: u32,
    /// The window can receive no more proofs.
    pub closed: bool,
}

/// See the action `hashRate`.
pub fn hash_rate(rows: &Rows, state: &State, block: u32, window: u32) -> Option<Rate> {
    let rules = rules(state);
    let current = rules.window_of(block);
    if window < state.first || window > current || window < current.saturating_sub(state.keep) {
        return None;
    }
    let (target, proofs) = match rows.windows.get_index_pk().get(&window) {
        Some(row) => (row.target, row.count),
        // No action was sent in it: no proof. Its target was computed
        // and not stored; it is computed again where the rows still say
        // how (a window after the newest row), and given as 0 where they
        // do not (a window passed over before the newest row).
        None => {
            let get = |w: u32| rows.windows.get_index_pk().get(&w).as_ref().map(known);
            let target = match (window.checked_sub(state.window), get(state.window)) {
                (Some(steps), Some(at)) if steps > 0 => {
                    roll(&rules, state.window.checked_sub(1).and_then(get), at, steps)
                        .1
                        .target
                }
                _ => [0u8; 32],
            };
            (target, 0)
        }
    };
    Some(Rate {
        hashesPerBlock: mining_core::hash_rate(&target, proofs, state.windowBlocks),
        target,
        proofs,
        closed: rules.closed(window, block),
    })
}

/// What `hashShare` answers.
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
pub struct Share {
    /// This chain's hash rate for the window over bitcoin's, in parts per
    /// billion, rounded down.
    pub partsPerBillion: u64,
    /// The bitcoin header the comparison is with: the relay's newest.
    pub bitcoinHeight: u32,
    pub bitcoinTarget: Target,
    pub proofs: u32,
    pub closed: bool,
}

/// The height and the target of the newest header of the bitcoin relay's
/// selected chain; nothing where no relay is installed, it is not set
/// up, or it holds no header at its own tip's height.
///
/// THE RELAY IS NOT A DEPENDENCY OF THE PACKAGE: it is looked for when
/// this is asked (an account with code), and only then called.
pub fn bitcoin_target() -> Option<(u32, Target)> {
    use psibase::ServiceWrapper;
    let relay = crate::btcrelay::Wrapper::SERVICE;
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    kv_get::<psibase::CodeRow, _>(&native, &psibase::code_key(relay)).ok()??;
    let state = crate::btcrelay::Wrapper::call().findState()?;
    let header = mining_core::unhex(&crate::btcrelay::Wrapper::call().findAt(state.height)?.raw)?;
    let bits = u32::from_le_bytes(header.get(72..76)?.try_into().ok()?);
    let target = mining_core::expand(bits);
    (target != [0u8; 32]).then_some((state.height, target))
}
