//! A CHAIN OF REQUESTS THAT ONLY READS, and the one table of what it is
//! refused.
//!
//! A view's request at the root of a chain can be marked ([`OnlyReads`]):
//! nobody pressed anything to have something done, so nothing is done
//! from it. Every host call a module makes in a chain under such a root
//! is looked up HERE, once, by the broker, before any host is handed it,
//! whichever plugin makes it: the plugin the view asked and every plugin
//! that one calls. So every host refuses the same call in the same words.
//!
//! ONLY READS MEANS: no transaction, no use of the person's private keys,
//! no outside host, nothing put before the person. A plugin's own tables
//! may be written, a subscription opened, the app's public keys read and
//! an ask made or opened. The mark holds WHAT THE MARKED REQUEST CAUSED,
//! for as long as that lives, also once the request itself is over: a
//! request to another plugin, and a task of a plugin's own that only
//! pauses and asks. It does not hold a plugin at an entry the request did
//! not cause (an item of a stream, a notification the plugin sent
//! itself), nor a request it makes there to another plugin: it keeps a
//! careless chain a read, and is no wall against a plugin that means to
//! step out.
//!
//! There are two marks, and the table says for each call under which it
//! is refused ([`refused`]). Its cases are with the broker's, where the
//! look-up is: each call of the table is made there under each mark.
//!
//! SHOWING STORED ACTIONS. An app's plugin hands the host a list of stored
//! actions (the plugin library's `show`), and each is shown by the app it
//! belongs to. The broker takes the list, says for each action whose it
//! is and whether that app's plugin says what it is, and gives each a
//! TICKET: a number of its own, used once. What it hands its host is one
//! packed record ([`Show`]), with nothing of the stored bytes in it. The
//! host answers where the show was taken (a page, a terminal's view: a
//! number of the host's own), and from then the tickets are open, until
//! another show is taken at that place or the place is gone
//! ([`Tickets`]). The owning app's view then makes THE CALL THAT SHOWS
//! ONE ACTION, entered under its ticket: the chain under it only reads,
//! and in it that app's plugin, and no other, is answered the stored
//! action. The cases are `tests/show.rs`.

use psibase_client_plugin::host::Stored;
use psibase_client_plugin::names::AccountNumber;
use psio::{PsszPack, PsszUnpack};
use std::collections::HashMap;

/// Why the chain under a root only reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlyReads {
    /// The dock asked an app's plugin for itself, with no press of the
    /// person behind it.
    Dock,
    /// The call shows a stored action: the owning app's own page or view
    /// asked its plugin what the action is.
    Show,
}

impl OnlyReads {
    /// The words a module is refused in, after the name of the host call
    /// it made and a colon.
    pub fn words(self) -> &'static str {
        match self {
            OnlyReads::Dock => {
                "this call may only read: the dock asked for itself, with no press of the person behind it"
            }
            OnlyReads::Show => {
                "this call may only read: it shows a stored action, and nothing is done from it"
            }
        }
    }
}

/// WHAT IS REFUSED UNDER EITHER MARK.
///   - a transaction, every call of one (nothing is signed, and none is
///     opened, added to, proved for or dropped);
///   - the person's keys: a secret opened, a signature, a key queued to be
///     published, a sealed module run, the vault's own keys and phrases,
///     and the vault's answer to an ask;
///   - a host outside the network;
///   - anybody shown or asked anything: a view put before the person, a
///     question, the question whether an app may send in the background,
///     a show of stored actions, and the file chooser with the four calls
///     that read and write by a chosen file.
const UNDER_EITHER: [&str; 32] = [
    "submit",
    "submit_with",
    "submit_under",
    "tx_open",
    "tx_callers",
    "tx_add",
    "tx_add_allowed",
    "tx_prove",
    "tx_submit",
    "tx_drop",
    "app_decap",
    "app_sign",
    "app_publish",
    "sealed_run",
    "sealed_run_shared",
    "vault_status",
    "vault_xpub",
    "vault_sign",
    "vault_names",
    "vault_ticket",
    "key_answer",
    "outside",
    "present",
    "ask",
    "background_ask",
    "show",
    "pick_files",
    "file_info",
    "read_file",
    "save_file",
    "write_file",
    "finish_file",
];

/// WHAT A CALL THAT SHOWS A STORED ACTION IS REFUSED BESIDE: the plugin
/// library's sentence for such a call is what a plugin's author reads, and
/// the table refuses what that sentence names. Nothing is done from a
/// show, so no presentation is ended from it either; a wake is how a
/// plugin does something later; and sealing and opening an app's data
/// uses the person's key. (The dock's own read is let through all five,
/// as it was before this table.)
const UNDER_A_SHOW: [&str; 5] = ["dismiss", "dismiss_to", "wake_at", "app_seal", "app_open"];

/// Whether the host call `method` is refused to a module in a chain whose
/// root is marked `mark`. What is not refused: a read (`query`, `read`,
/// `read_at`, `subscribe`), the module's tables and events, a call to
/// another plugin, the app's public keys, the names of accounts, which
/// code checks a key, a pause, whether sending in the background is
/// switched on, and the making and the opening of an ask.
pub fn refused(mark: OnlyReads, method: &str) -> bool {
    UNDER_EITHER.contains(&method) || (mark == OnlyReads::Show && UNDER_A_SHOW.contains(&method))
}

/// THE MOST STORED ACTIONS SHOWN AT ONCE, at every place together, counted
/// when a show comes: the tickets that are open, those of the shows the
/// host was handed and has not answered, and those of the shows that wait
/// for a plugin. One more is refused.
pub const MAX_OPEN_TICKETS: usize = 64;

/// THE MOST OF THEM THAT THE SHOWS OF ONE ASKING APP HOLD: half, counted
/// as the whole is, over the shows that one app's plugin made (the app
/// whose page asked, not the app a stored action belongs to).
///
/// WHY HALF. An app with one page shows as many as one show holds (the
/// plugin library's `MAX_SHOWN`, 16) and shows as many again while the
/// first are still open at its place, since where a show is taken is
/// known only when the host answers it: twice sixteen. With one app at
/// its half, another app has as much for its own show and its own show
/// again. So no one app keeps another app's show from being taken: to
/// refuse a third app it takes two that both stand at their half.
///
/// WHAT IT COSTS: an app shown at two places, with sixteen at each, shows
/// no sixteen again while both are open.
pub const MAX_OPEN_TICKETS_OF_ONE_APP: usize = MAX_OPEN_TICKETS / 2;

/// WHAT THE BROKER HANDS ITS HOST AS THE BODY OF THE HOST CALL `show`: one
/// packed record. The host answers it by saying where the show was taken
/// (`Broker::show_taken`) or by refusing it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Show {
    /// The request of the view that asked, at the root of the chain the
    /// show was made in, as the host numbered it: by it the host knows
    /// which page, or which view of a terminal, the show is for.
    pub root: u64,
    /// One for each stored action of the show, in the show's order.
    pub items: Vec<ShowItem>,
}

/// One stored action of a [`Show`], with nothing of its own bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ShowItem {
    /// The number a call that shows this action is entered under.
    pub ticket: u64,
    /// The app the action belongs to: the account of its service, or of
    /// the service's front.
    pub app: AccountNumber,
    /// Whether that app's plugin has the method by which an app says what
    /// a stored action is. False too where the app has no plugin here and
    /// where the account's number spells no name.
    pub says: bool,
}

/// What is kept with a ticket: the app the action belongs to, and the
/// stored action.
pub(crate) type Kept = (AccountNumber, Stored);

/// THE TICKETS. A number is given once in a run, from 1 on.
#[derive(Default)]
pub(crate) struct Tickets {
    /// The number given last.
    last: u64,
    /// The open tickets: where each one's show was taken, the app whose
    /// plugin made that show, and what is kept with the ticket.
    open: HashMap<u64, (u64, String, Kept)>,
    /// The shows the host was handed and has not answered, by the host
    /// call's number: the app whose plugin made the show, and the show's
    /// tickets in its order.
    handed: HashMap<u64, (String, Vec<(u64, Kept)>)>,
}

impl Tickets {
    /// How many tickets are open.
    pub(crate) fn open(&self) -> usize {
        self.open.len()
    }

    /// How many count towards [`MAX_OPEN_TICKETS`] here: the open ones and
    /// those of the shows handed out.
    pub(crate) fn counted(&self) -> usize {
        self.open.len()
            + self
                .handed
                .values()
                .map(|(_, tickets)| tickets.len())
                .sum::<usize>()
    }

    /// How many of them are of the shows `asker`'s plugin made: what
    /// counts here towards [`MAX_OPEN_TICKETS_OF_ONE_APP`].
    pub(crate) fn counted_of(&self, asker: &str) -> usize {
        let open = self.open.values().filter(|(_, by, _)| by == asker);
        let handed = self.handed.values().filter(|(by, _)| by == asker);
        open.count() + handed.map(|(_, tickets)| tickets.len()).sum::<usize>()
    }

    /// A show that `asker`'s plugin made is handed to the host as the host
    /// call `call`: a ticket for each of `kept`, in order. Their numbers.
    pub(crate) fn hand_out(&mut self, call: u64, asker: &str, kept: Vec<Kept>) -> Vec<u64> {
        let tickets: Vec<(u64, Kept)> = kept
            .into_iter()
            .map(|kept| {
                self.last += 1;
                (self.last, kept)
            })
            .collect();
        let numbers = tickets.iter().map(|(ticket, _)| *ticket).collect();
        self.handed.insert(call, (asker.to_string(), tickets));
        numbers
    }

    /// Whether the host call `call` is a show that was handed out and is
    /// not answered.
    pub(crate) fn handed_out(&self, call: u64) -> bool {
        self.handed.contains_key(&call)
    }

    /// What is kept with `ticket`, while it is open.
    pub(crate) fn get(&self, ticket: u64) -> Option<&Kept> {
        self.open.get(&ticket).map(|(_, _, kept)| kept)
    }

    /// How many shows are handed out and not answered.
    pub(crate) fn handed(&self) -> usize {
        self.handed.len()
    }

    /// The host took the show handed out as `call` at `place`: what that
    /// place held ends, and the show's tickets are open there. False, and
    /// nothing changes, where no such show is handed out.
    pub(crate) fn taken(&mut self, call: u64, place: u64) -> bool {
        let Some((asker, tickets)) = self.handed.remove(&call) else {
            return false;
        };
        self.place_gone(place);
        for (ticket, kept) in tickets {
            self.open.insert(ticket, (place, asker.clone(), kept));
        }
        true
    }

    /// The place is gone, or shows something else: its tickets end.
    pub(crate) fn place_gone(&mut self, place: u64) {
        self.open.retain(|_, (at, _, _)| *at != place);
    }

    /// Of the shows handed out, keeps those whose host call `still_open`
    /// says is open: the tickets of a show the host refused, or that
    /// nobody waits for any more, never open.
    pub(crate) fn keep_handed(&mut self, still_open: impl Fn(u64) -> bool) {
        self.handed.retain(|call, _| still_open(*call));
    }
}
