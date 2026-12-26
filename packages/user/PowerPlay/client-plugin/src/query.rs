//! The plugin's live schema (`powerplay_client_api::live`), answered from
//! the plugin's picture and from nothing else.
//!
//! A resolver never waits and asks nobody: the parts it needs it NOTES
//! ([`Root::reads`]) and answers from what is held of them, empty for the
//! moment where nothing is; whoever runs the query then has what is
//! missing read and runs it once more.
//!
//! The person's own unconfirmed changes are laid over what is held, and
//! the answer then says so ([`Root::pending`]).

use crate::api::live::{self, Mine, Paid, Round, Stake, State};
use crate::picture::{self, Change, Part, Reads};
use powerplay_core::{closed, share, MAX_BATCH, TARGET_WINS, WINDOW_SECONDS};
use std::cell::{Cell, RefCell};

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// The parts this run selected.
    pub reads: RefCell<Reads>,
    /// Whether the answer includes what the chain has not yet said.
    pub pending: Cell<bool>,
}

impl Root {
    pub fn new(user: String) -> Root {
        Root {
            user,
            reads: RefCell::default(),
            pending: Cell::new(false),
        }
    }

    fn note(&self, part: Part) {
        self.reads.borrow_mut().insert(part);
    }

    /// What the person holds in a round as it is said: with the wins
    /// they sent that the chain has not yet said. None: nothing held and
    /// nothing sent.
    fn stake(&self, window: u32, held: Option<picture::Stake>) -> Option<Stake> {
        let (mut sending, mut next) = (0, 0);
        for change in picture::unconfirmed() {
            if let Change::Sending {
                window: of,
                wins,
                next: after,
            } = change
            {
                if of == window {
                    sending += wins;
                    next = next.max(after);
                }
            }
        }
        if sending != 0 {
            self.pending.set(true);
        }
        let held = match held {
            Some(held) => held,
            None if sending != 0 => picture::Stake::default(),
            None => return None,
        };
        Some(Stake {
            window,
            weight: held.weight,
            next: held.next.max(next),
            token: held.token,
            share: share(held.pot, held.weight, held.total),
            sending,
            closes_at: (u64::from(window) + 2) * u64::from(WINDOW_SECONDS),
            // (What the chain has said of the time: the window of the
            // newest round it opened. Whoever says a stake selects the
            // head with it from the start, `round` and `me`, so that a
            // stake that appears later has nothing read for it.)
            closed: picture::head().is_some_and(|head| closed(window, head.newest)),
        })
    }

    /// The round of a window as it is said, with what the person holds
    /// in it. None: no such round is held.
    fn round(&self, window: u32) -> Option<Round> {
        self.note(Part::Head);
        self.note(Part::Round(window));
        // (Nobody signed in holds nothing: nothing of theirs is read.)
        let held = (!self.user.is_empty())
            .then(|| {
                self.note(Part::Stake(window));
                picture::stake(window)
            })
            .flatten();
        let round = picture::round(window)?;
        let seconds = u64::from(WINDOW_SECONDS);
        Some(Round {
            window,
            seed: round.seed,
            difficulty: round.difficulty,
            program: round.program,
            token: round.token,
            pot: round.pot,
            weight: round.weight,
            wins: round.wins,
            best: round.best,
            finder: round.finder,
            opens_at: u64::from(window) * seconds,
            closes_at: (u64::from(window) + 2) * seconds,
            mine: self.stake(window, held),
        })
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// What mining runs by: the token and the pot of a round opened from
    /// now on, the newest round, and the fixed figures of a window. Null:
    /// mining has not been started.
    fn state(&self) -> Option<State> {
        self.note(Part::Head);
        let head = picture::head()?;
        Some(State {
            token: head.token,
            label: head.label,
            precision: head.precision,
            pot: head.pot,
            newest: head.newest,
            window_seconds: WINDOW_SECONDS,
            target_wins: TARGET_WINS,
            max_batch: MAX_BATCH as u32,
        })
    }

    /// The rounds of these windows, in the order asked: null where no
    /// round was opened, or the round is paid and nothing is kept of it.
    /// At most 16; more fails.
    ///
    /// - `windows`: The windows meant. The window of a time is its
    ///   seconds since 1970 over `State.windowSeconds`, rounded down.
    fn rounds(&self, windows: Vec<u32>) -> Result<Vec<Option<Round>>, String> {
        if windows.len() > live::MAX_ROUNDS {
            return Err("at most 16 rounds in one query".to_string());
        }
        Ok(windows
            .into_iter()
            .map(|window| self.round(window))
            .collect())
    }

    /// The newest round the chain has opened and the round of the window
    /// before it, newest first: null in its place where that window has
    /// no round (none was opened, or it is paid and nothing is kept of
    /// it). Empty: mining has not been started, or no round was opened
    /// yet. It changes when the service says a round was opened: the
    /// asker names no window and needs no clock.
    fn latest(&self) -> Vec<Option<Round>> {
        self.note(Part::Head);
        match picture::head() {
            Some(head) if head.newest != 0 => [head.newest, head.newest - 1]
                .into_iter()
                .map(|window| self.round(window))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The signed-in person's own: what they have earned and is not yet
    /// paid, what they hold in rounds not yet credited to them, and all
    /// they were ever paid. It fails with `not-signed-in` if nobody is
    /// signed in.
    fn me(&self) -> Result<Mine, String> {
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        self.note(Part::Head);
        self.note(Part::Mine);
        let mine = picture::mine()?;
        let changes = picture::unconfirmed();
        let collecting = changes.contains(&Change::Collecting);
        if collecting {
            self.pending.set(true);
        }
        let more = mine.held.len() >= picture::MAX_HELD;
        let mut windows: Vec<u32> = mine.held.keys().copied().collect();
        // (Wins sent in a round the person holds nothing in yet: its row
        // shows, where the list has room for it.)
        for change in &changes {
            if let Change::Sending { window, .. } = change {
                if !windows.contains(window) && !more {
                    windows.push(*window);
                }
            }
        }
        windows.sort_unstable();
        Ok(Mine {
            number: picture::number_of(&self.user).unwrap_or(0),
            account: self.user.clone(),
            token: mine.token,
            earned: mine.earned,
            paid: mine
                .paid
                .iter()
                .map(|(token, amount)| Paid {
                    token: *token,
                    amount: *amount,
                })
                .collect(),
            rounds: windows
                .into_iter()
                .filter_map(|window| self.stake(window, mine.held.get(&window).copied()))
                .collect(),
            more,
            collecting,
        })
    }
}
