use crate::api::live::{Block, Fork, ForkBlock, Recent, FORKS_KEPT, WINDOW};
use crate::service::{self, Range};
use psibase_client_plugin::{self as pcp, host, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

pub const SEED: u32 = 300;
pub const FORK_RECHECK: u32 = 60;

#[derive(Default)]
pub struct Chain {
    blocks: VecDeque<Block>,
    read: bool,
    has_older: bool,
    forks: Vec<Fork>,
    head: u32,
    tried: Option<u32>,
    failure: String,
}

impl Chain {
    pub fn recent(&self) -> Recent {
        Recent {
            blocks: self.blocks.iter().cloned().collect(),
            read: self.read,
            failure: self.failure.clone(),
            forks: self.forks.clone(),
        }
    }

    pub fn replace(&mut self, current: &[Block], seen_at: u64) {
        let first = current.first().map_or(0, |block| block.block_num);
        let mut forks = Vec::new();
        let mut kept = VecDeque::new();
        for held in std::mem::take(&mut self.blocks) {
            match current.iter().find(|now| now.block_num == held.block_num) {
                None if held.block_num < first => kept.push_back(held),
                None => {}
                Some(now) => {
                    if now.id != held.id {
                        forks.push(Fork {
                            block_num: held.block_num,
                            seen_at,
                            abandoned: vec![ForkBlock {
                                id: held.id,
                                producer: held.producer,
                                time: held.time,
                            }],
                            adopted: ForkBlock {
                                id: now.id.clone(),
                                producer: now.producer.clone(),
                                time: now.time,
                            },
                        });
                    }
                    kept.push_back(now.clone());
                }
            }
        }
        forks.reverse();
        forks.append(&mut self.forks);
        forks.truncate(FORKS_KEPT as usize);
        self.forks = forks;
        self.blocks = kept;
    }

    pub fn append(&mut self, newer: Vec<Block>) {
        self.blocks.extend(newer);
        self.trim();
    }

    pub fn prepend(&mut self, older: Vec<Block>) {
        for block in older.into_iter().rev() {
            self.blocks.push_front(block);
        }
        self.trim();
    }

    fn trim(&mut self) {
        while self.blocks.len() > WINDOW as usize {
            self.blocks.pop_front();
        }
    }
}

thread_local! {
    static CHAIN: RefCell<Chain> = RefCell::default();
    static CHANGED: Signal = Signal::new();
    static KICKED: Signal = Signal::new();
    static WATCHERS: Cell<u32> = const { Cell::new(0) };
    static FOLLOWING: Cell<bool> = const { Cell::new(false) };
    static READING: Cell<bool> = const { Cell::new(false) };
    static FOLLOWED: Cell<bool> = const { Cell::new(false) };
}

fn with<R>(f: impl FnOnce(&mut Chain) -> R) -> R {
    CHAIN.with(|chain| f(&mut chain.borrow_mut()))
}

fn tell() {
    CHANGED.with(Signal::notify_all);
}

fn kick() {
    KICKED.with(Signal::notify_all);
}

pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

pub fn recent() -> Recent {
    with(|chain| chain.recent())
}

pub fn block() -> u32 {
    with(|chain| chain.blocks.back().map_or(0, |block| block.block_num))
}

pub fn followed() -> bool {
    FOLLOWED.with(Cell::get)
}

fn set_followed(now: bool) {
    if FOLLOWED.with(|followed| followed.replace(now)) != now {
        tell();
    }
}

pub struct Watching;

impl Drop for Watching {
    fn drop(&mut self) {
        let _ = WATCHERS.try_with(|watchers| watchers.set(watchers.get().saturating_sub(1)));
    }
}

pub fn watch() -> Watching {
    WATCHERS.with(|watchers| watchers.set(watchers.get() + 1));
    with(|chain| {
        if !chain.failure.is_empty() {
            chain.tried = None;
        }
    });
    if !FOLLOWING.with(|following| following.replace(true)) {
        pcp::spawn(follow());
    }
    if !READING.with(|reading| reading.replace(true)) {
        pcp::spawn(keep_current());
    }
    kick();
    Watching
}

async fn follow() -> Result<()> {
    loop {
        let mut updates = host::subscribe_head();
        let mut heard = false;
        while let Some(Ok(update)) = updates.next().await {
            heard = true;
            with(|chain| chain.head = update.block);
            set_followed(true);
            kick();
        }
        set_followed(false);
        if !heard {
            FOLLOWING.with(|following| following.set(false));
            return Ok(());
        }
    }
}

async fn keep_current() -> Result<()> {
    loop {
        let kicked = KICKED.with(Signal::wait);
        let due = WATCHERS.with(Cell::get) > 0 && with(|chain| chain.tried != Some(chain.head));
        if due {
            bring_current().await;
        } else {
            kicked.await;
        }
    }
}

async fn bring_current() {
    let target = with(|chain| chain.head);
    let failure = loop {
        match take_newer(target).await {
            Ok((moved, more)) => {
                let filled = fill_older(target).await.unwrap_or(false);
                if moved || filled {
                    tell();
                }
                if !(moved && more) {
                    break String::new();
                }
            }
            Err(error) => break error.text().to_string(),
        }
    };
    let said = with(|chain| {
        chain.tried = Some(target);
        std::mem::replace(&mut chain.failure, failure.clone()) != failure
    });
    if said {
        tell();
    }
}

async fn take_newer(target: u32) -> Result<(bool, bool)> {
    let (read, last) = with(|chain| {
        (
            chain.read,
            chain
                .blocks
                .back()
                .map(|block| (block.block_num, block.id.clone())),
        )
    });
    let range = match (&last, read) {
        (Some((number, _)), true) => Range {
            gt: Some(*number),
            first: Some(WINDOW),
            ..Range::default()
        },
        _ => Range {
            last: Some(SEED),
            ..Range::default()
        },
    };
    let page = service::blocks(&range, target).await?;
    let newer: Vec<Block> = page
        .blocks
        .into_iter()
        .filter(|block| {
            last.as_ref()
                .map_or(true, |(number, _)| block.block_num > *number)
        })
        .collect();
    let mut current = None;
    if let (Some((number, id)), Some(next)) = (&last, newer.first()) {
        if next.block_num == number + 1 && next.previous != *id {
            let held = with(|chain| chain.blocks.len() as u32);
            let again = Range {
                le: Some(*number),
                last: Some(FORK_RECHECK.min(held)),
                ..Range::default()
            };
            current = Some(service::blocks(&again, target).await?.blocks);
        }
    }
    let now = pcp::now_ms();
    Ok(with(|chain| {
        let moved = !chain.read || !newer.is_empty() || current.is_some();
        let more = chain.read && page.has_next_page;
        if !chain.read {
            chain.has_older = page.has_previous_page;
        }
        if let Some(current) = &current {
            chain.replace(current, now);
        }
        chain.append(newer);
        chain.read = true;
        (moved, more)
    }))
}

async fn fill_older(target: u32) -> Result<bool> {
    let wanted = with(|chain| {
        let held = chain.blocks.len() as u32;
        (chain.has_older && held > 0 && held < SEED)
            .then(|| (chain.blocks[0].block_num, SEED - held))
    });
    let Some((first, missing)) = wanted else {
        return Ok(false);
    };
    let range = Range {
        lt: Some(first),
        last: Some(missing),
        ..Range::default()
    };
    let page = service::blocks(&range, target).await?;
    Ok(with(|chain| {
        chain.has_older = page.has_previous_page;
        let any = !page.blocks.is_empty();
        chain.prepend(page.blocks);
        any
    }))
}
