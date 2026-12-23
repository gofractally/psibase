//! HOME'S SETTINGS IN A TERMINAL: `clpsi settings` from a command line, and
//! the client's own settings screen ([`crate::settings_screen`]). The first
//! piece: the appearance.
//!
//! EVERYTHING THAT KNOWS WHAT IS STORED IS IN THIS FILE: the file's name,
//! Home's plugin's two methods, the record, the sealing, and every
//! sentence a person reads about them. The command and the screen go
//! through the same steps ([`read`], [`kept`], [`choose`],
//! [`Change::came`]); the screen holds a [`Kept`] and asks it for its
//! lines, and never looks inside.
//!
//! What a person chooses in Home's Settings is kept for the account in ONE
//! FILE of the account's own files, `apps/home/preferences`, which the
//! account's vault sealed: HOME'S SETTINGS RECORD
//! ([`home_client_api::settings::HomeSettings`]), read and written the one
//! way every settings record is ([`psibase_client_plugin::settings`]: `get`
//! and `set`). This command reaches the file as the host's own shell: it
//! asks Home's plugin as Home's own view ([`Driver::ask_as_the_dock`]), and
//! has the vault seal and open through the one door a shell has
//! ([`AppSealCall::of_the_shell`]: the dock's app, and no other's). (Home's
//! page moves to the record, and to the same two methods, in a change of
//! its own. Until then a file the page wrote is no record to this
//! terminal, which says so and leaves it.)
//!
//! THE FILE HAS MORE THAN ONE WRITER: the page on each of a person's
//! devices, and this terminal. It is read WITH THE ID IT WAS READ AT
//! (`settings_file`) and written by naming that id (`settings_write_if`):
//! the chain takes the write only while the file is still what was read.
//! Where it changed in between, it is read again, the ONE member is put
//! into what is there now, and that is written. After [`TRIES`] writes that
//! were not taken the person is told, and nothing was written.
//!
//! THE RULES:
//!   - `clpsi settings` WRITES NOTHING. Only the person's own
//!     `clpsi settings appearance <word>` writes, and then one member of
//!     the record: every other member is written back as it was read.
//!   - NO DEFAULT IS SHOWN AS IF IT WERE THE PERSON'S. Where nothing was
//!     chosen, that is said. Where the file cannot be read (the vault is
//!     locked, or was never handed this account's secret), THAT is said,
//!     and no appearance is.
//!   - WHAT IS THERE IS NOT WRITTEN OVER UNREAD. A file that does not open,
//!     or that is no record of this build's (another version's, too large,
//!     not the record's packed form), is said so and left.
//!   - WHAT A LATER BUILD WROTE IS NOT LOST. A record with members this
//!     build does not know is shown as far as it is known, and a choice is
//!     refused: written back from here it would have lost them. (The one
//!     way from a record that was read to `set` is `Got::known`.)

use crate::appkeys;
use crate::driver::{Driver, NO_LIMIT};
use crate::vaultd::VaultClient;
use crate::views::SeatId;
use home_client_api::settings::{Appearance, HomeSettings};
use home_client_api::{SettingsFile, SettingsWrite};
use psibase_broker::broker::{AppSealCall, DOCK_APP};
use psibase_client_plugin::envelope::ERROR;
use psibase_client_plugin::failure_parts;
use psibase_client_plugin::settings::{self as record, Got, Refused};
use psibase_vault::sealing::fault;

/// Home: the app whose plugin keeps the file, and the app the shell has
/// data sealed as.
const HOME: &str = DOCK_APP;
/// The file's name in Home's folder, and the name its bytes are sealed under.
const FILE: &str = home_client_api::SETTINGS_FILE;
/// Home's plugin's two methods for a file more than one writer changes:
/// the file with the id it was read at, and the write that names that id.
const READ: &str = "settings_file";
const WRITE: &str = "settings_write_if";

/// The most writes one choice asks for: each after the first because the
/// file was changed from somewhere else since it was read.
pub const TRIES: usize = 3;

/// The appearances as a person types them, in the order Home's Settings
/// lists them.
pub const APPEARANCES: [&str; 3] = ["dark", "auto", "light"];
/// What each is in the record, in the same order.
const LOOKS: [Appearance; 3] = [Appearance::Dark, Appearance::Auto, Appearance::Light];
/// And as Home's Settings names it.
const NAMED: [&str; 3] = ["Dark", "Auto", "Light"];

// WHAT A PERSON READS.
/// A command of nobody's (as `clpsi outside` and `clpsi background` say it).
pub const NOBODY: &str = "sign in first: the settings are an account's on a network";
const KEPT: &str = "kept in your Files, readable only by you";
const NOT_CHOSEN: &str = "appearance: not chosen yet";
const NOT_KEPT_YET: &str = "once chosen, it is kept in your Files, readable only by you";
const LEFT: &str = "It is left as it is: nothing is shown and nothing is written";
const DOES_NOT_OPEN: &str = "what your Files keep as Home's settings does not open for this account: it was changed, or it is another account's. It is left as it is: nothing is shown and nothing is written";
const NO_PLACE: &str = "not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again";
const NEWER: &str = "a newer version wrote what your Files keep as Home's settings, and this clpsi cannot change it without losing what it does not know";
const NO_FILE_ANSWER: &str = "Home answered what is no settings file";
const NO_WRITE_ANSWER: &str =
    "Home answered what is no answer to a write: whether it was written is not known";
const NO_REASON: &str = "Home refused, and did not say why";

/// A file that opened and is no record of this build's: the record's own
/// word for why (another version's, too large, not its packed form), in
/// the sentence it ends.
fn not_a_record(refused: &Refused) -> String {
    format!("what your Files keep as Home's settings is {refused}. {LEFT}")
}

/// The record with the choice in it has no bytes (it is past the most a
/// record takes): the record's own word for why.
fn not_saved(refused: &Refused) -> String {
    format!("not changed: Home's settings could not be saved: {refused}")
}

/// Every write of the choice found the file changed since it was read.
fn outrun() -> String {
    format!("not changed: what your Files keep as Home's settings was changed from somewhere else each of the {TRIES} times this was written. Nothing was written: choose again")
}

/// Who is signed in, and where.
pub struct Who {
    /// The account; empty: nobody is signed in.
    pub user: String,
    /// The node's address, as it was given.
    pub api: String,
    /// The network's id.
    pub chain: String,
}

impl Who {
    /// Who a terminal's driver is signed in as, and where.
    pub fn of(driver: &Driver) -> Who {
        Who {
            user: driver.user.clone(),
            api: driver.apps.node.api.clone(),
            chain: driver.chain.clone(),
        }
    }

    /// As `clpsi login` says it.
    pub fn line(&self) -> String {
        format!(
            "signed in as {} on {} (network {}…)",
            self.user,
            self.api,
            &self.chain[..self.chain.len().min(16)]
        )
    }
}

/// What the command says: the lines it prints, and, where it could not do
/// what was asked, why (the command fails with that, after the lines).
#[derive(Debug, PartialEq, Eq)]
pub struct Said {
    pub lines: Vec<String>,
    pub failed: Option<String>,
}

/// WHAT IS REFUSED BEFORE ANYTHING IS OPENED OR ASKED: a word that is no
/// appearance, and a command of nobody's. Else the appearance to choose:
/// which of [`APPEARANCES`] (none: the command only shows).
pub fn accepted(user: &str, word: Option<&str>) -> Result<Option<usize>, String> {
    let change = match word {
        None => None,
        Some(word) => Some(
            APPEARANCES
                .iter()
                .position(|known| known.eq_ignore_ascii_case(word))
                .ok_or_else(|| format!("`{word}` is not an appearance: dark, auto or light"))?,
        ),
    };
    if user.is_empty() {
        return Err(NOBODY.to_string());
    }
    Ok(change)
}

/// THE COMMAND: who is signed in, the appearance the account's file says
/// (chosen now, where `word` is given), and where it is kept.
pub async fn run(driver: &mut Driver, vault: &VaultClient, who: &Who, word: Option<&str>) -> Said {
    let change = match accepted(&who.user, word) {
        Ok(change) => change,
        Err(why) => {
            return Said {
                lines: Vec::new(),
                failed: Some(why),
            }
        }
    };
    let mut lines = vec![who.line()];
    let failed = match appearance(driver, vault, &who.user, change).await {
        Ok(more) => {
            lines.extend(more);
            None
        }
        Err(why) => Some(why),
    };
    Said { lines, failed }
}

/// The lines about the appearance, or why there are none.
async fn appearance(
    driver: &mut Driver,
    vault: &VaultClient,
    user: &str,
    change: Option<usize>,
) -> Result<Vec<String>, String> {
    // (The person's own command for the dock: it stands in for the dock's view for as long
    // as it runs, as `clpsi <app> <command>` does for an app's. A clpsi with a broker of its
    // own has the one terminal, 0.)
    driver.stand_in(HOME);
    let asked = read(driver, 0)?;
    let was = kept(vault, user, answered(driver, asked).await)?;
    let Some(to) = change else {
        return Ok(was.lines());
    };
    let Some(mut change) = choose(driver, 0, vault, user, &was, to)? else {
        return Ok(was.lines());
    };
    // The write, and where the file changed in between the read and the write after it:
    // the command has nothing else to do.
    loop {
        driver.settle();
        let awaited = change.pending;
        change = match change.came(driver, 0, vault, user) {
            Came::Waits(change) => change,
            Came::Done(now) => return Ok(now.lines()),
            Came::Not(why, _) => return Err(why),
        };
        // (Until something comes, or a time somebody set: the wait has no clock of its own.
        // What was asked just now is carried first.)
        if change.pending == awaited {
            driver.step(NO_LIMIT).await;
        }
    }
}

/// The answer to `pending`, waited for: the command has nothing else to do.
async fn answered(driver: &mut Driver, pending: Pending) -> Result<Vec<u8>, String> {
    loop {
        driver.settle();
        if let Some(answer) = answer(driver, pending) {
            return answer;
        }
        // (Until something comes, or a time somebody set: the wait has no clock of its own.)
        driver.step(NO_LIMIT).await;
    }
}

// ---------------------------------------------------------------------
// The steps, for the command and for the screen

/// A QUESTION PUT TO HOME'S PLUGIN, until its answer is taken ([`answer`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending(u64);

impl Pending {
    /// Nobody waits for the answer any more (the screen that asked was
    /// left): it is dropped when it comes. What was asked for is still
    /// done: a write that was asked for is written, while the file is what
    /// that write names.
    pub fn let_go(self, driver: &mut Driver) {
        driver.own_let_go(self.0);
    }
}

/// What the file held when it was read.
#[derive(Clone)]
enum Read {
    /// The account has no file yet.
    Nothing,
    /// The record, whole: this build knows every member of it, and may
    /// write it back with one of them changed.
    Known(HomeSettings),
    /// A later build wrote more than this one knows: the record as it was
    /// read, to show what is known of it. It is never written back.
    Later(Got<HomeSettings>),
}

/// WHAT THE ACCOUNT'S FILE SAYS, as it was read. All a caller has of what
/// is stored: it is asked for its lines.
#[derive(Clone)]
pub struct Kept {
    /// The id the file was read at, which a write names; none: no file.
    was: Option<[u8; 36]>,
    read: Read,
}

impl Kept {
    /// The appearance and where it is kept: what `clpsi settings` prints.
    pub fn lines(&self) -> Vec<String> {
        match self.chosen() {
            None => vec![NOT_CHOSEN.to_string(), NOT_KEPT_YET.to_string()],
            Some(which) => vec![format!("appearance: {}", named(which)), KEPT.to_string()],
        }
    }

    /// Which of [`APPEARANCES`] is kept. None: nothing was chosen.
    pub fn chosen(&self) -> Option<usize> {
        let kept = match &self.read {
            Read::Nothing => None,
            Read::Known(record) => record.appearance,
            Read::Later(got) => got.shown().appearance,
        }?;
        LOOKS.iter().position(|look| *look == kept)
    }
}

/// A CHOICE ON ITS WAY INTO THE FILE: the question that is awaited now, and
/// what to do when its answer has come ([`Change::came`]).
pub struct Change {
    /// The write, or the read after a write that was not taken.
    pub pending: Pending,
    awaited: Awaited,
    /// What the file said when it was last read: what the write is over.
    over: Kept,
    /// Which of [`APPEARANCES`] was chosen.
    to: usize,
    /// How many writes the choice has asked for.
    writes: usize,
}

enum Awaited {
    /// The write of this record.
    Write(HomeSettings),
    /// The file, read again: it was changed from somewhere else.
    Read,
}

/// What came for a [`Change`].
pub enum Came {
    /// Nothing yet, or the next question was asked: it is awaited.
    Waits(Change),
    /// The choice is in the file: what is kept now.
    Done(Kept),
    /// Not written, and why. With it what the file said when it was last
    /// read. None: it was read again, and what is there now cannot be
    /// read (the reason says so): nothing of it is to be shown.
    Not(String, Option<Kept>),
}

impl Change {
    /// What is kept until the choice is written, as far as it was read.
    pub fn over(&self) -> &Kept {
        &self.over
    }

    /// Which of [`APPEARANCES`] was chosen.
    pub fn to(&self) -> usize {
        self.to
    }

    /// WHAT CAME FOR IT, for the terminal `seat`. The write was taken: done.
    /// It was not, because the file is no longer what was read: the file is
    /// asked for again, and when that has come the choice is put into what
    /// is there NOW and written, at most [`TRIES`] writes in all. Nothing
    /// waits here: it is called when something happened.
    pub fn came(self, driver: &mut Driver, seat: SeatId, vault: &VaultClient, user: &str) -> Came {
        let Some(answer) = answer(driver, self.pending) else {
            return Came::Waits(self);
        };
        match self.awaited {
            Awaited::Write(record) => {
                let written = answer.and_then(|said| {
                    psio::from_pssz::<SettingsWrite>(&said).map_err(|why| {
                        crate::dev_log(&format!("settings: the answer to a write: {why}"));
                        NO_WRITE_ANSWER.to_string()
                    })
                });
                match written {
                    Err(why) => Came::Not(why, Some(self.over)),
                    Ok(SettingsWrite::Written(id)) => Came::Done(Kept {
                        was: Some(id),
                        read: Read::Known(record),
                    }),
                    Ok(SettingsWrite::Changed(_)) if self.writes >= TRIES => {
                        Came::Not(outrun(), Some(self.over))
                    }
                    Ok(SettingsWrite::Changed(_)) => match read(driver, seat) {
                        Ok(pending) => Came::Waits(Change {
                            pending,
                            awaited: Awaited::Read,
                            over: self.over,
                            to: self.to,
                            writes: self.writes,
                        }),
                        Err(why) => Came::Not(why, Some(self.over)),
                    },
                }
            }
            Awaited::Read => {
                let now = match kept(vault, user, answer) {
                    Ok(now) => now,
                    Err(why) => return Came::Not(why, None),
                };
                match write(driver, seat, vault, user, &now, self.to, self.writes + 1) {
                    // (Whoever wrote meanwhile chose the same: nothing is left to write.)
                    Ok(None) => Came::Done(now),
                    Ok(Some(change)) => Came::Waits(change),
                    Err(why) => Came::Not(why, Some(now)),
                }
            }
        }
    }
}

/// THE READ IS ASKED, for the terminal `seat`: Home's plugin, as Home's own
/// view, for the account's file with the id it is read at.
pub fn read(driver: &mut Driver, seat: SeatId) -> Result<Pending, String> {
    join(driver).map_err(|error| format!("{error:#}"))?;
    ask(driver, seat, READ, psio::to_pssz(&()))
}

/// WHAT THE READ GAVE (`answer`: [`answer`]'s): the file opened by the vault
/// and read as Home's record. Why not, where the vault cannot open it or it
/// is no record of this build's: then nothing of it is shown, and nothing
/// is written over it.
pub fn kept(
    vault: &VaultClient,
    user: &str,
    answer: Result<Vec<u8>, String>,
) -> Result<Kept, String> {
    let file: Option<SettingsFile> = psio::from_pssz(&answer?).map_err(|why| {
        crate::dev_log(&format!("settings: the answer to a read: {why}"));
        NO_FILE_ANSWER.to_string()
    })?;
    let Some(file) = file else {
        return Ok(Kept {
            was: None,
            read: Read::Nothing,
        });
    };
    let plain = vaulted(vault, user, true, file.bytes)?;
    let got = record::get::<HomeSettings>(&plain).map_err(|refused| not_a_record(&refused))?;
    Ok(Kept {
        was: Some(file.id),
        // (The record's own rule decides which it is: `known` gives the record only where
        // the bytes hold nothing but what this build knows.)
        read: match got.clone().known() {
            Ok(record) => Read::Known(record),
            Err(_) => Read::Later(got),
        },
    })
}

/// WHETHER A CHOICE COULD BE WRITTEN NOW, as far as can be said before
/// anybody tries: so that a person who cannot choose is told why beside the
/// choice, and not after pressing. Why not, in the sentence the attempt
/// would end with (the vault is locked, has no password yet, or does not
/// hold what it seals with for this account; a later build wrote the file).
pub fn could_choose(vault: &VaultClient, user: &str, kept: &Kept) -> Result<(), String> {
    match kept.read {
        // (The vault opened what is kept: it is unlocked, and holds what it seals with.)
        Read::Known(_) => Ok(()),
        Read::Later(_) => Err(NEWER.to_string()),
        // (Nothing was there to open. It is asked to seal nothing, and what comes back is dropped.)
        Read::Nothing => vaulted(vault, user, false, Vec::new()).map(|_| ()),
    }
}

/// A CHOICE, for the terminal `seat`: the appearance `to` (which of
/// [`APPEARANCES`]) in place of what `kept` says, every other member as it
/// was read, sealed, and Home's plugin asked to write it IF THE FILE IS
/// STILL WHAT WAS READ. None: `to` is kept already, and nothing is written
/// (as the page writes nothing for a change that changes nothing).
pub fn choose(
    driver: &mut Driver,
    seat: SeatId,
    vault: &VaultClient,
    user: &str,
    kept: &Kept,
    to: usize,
) -> Result<Option<Change>, String> {
    write(driver, seat, vault, user, kept, to, 1)
}

/// The choice's write number `writes`, over what `kept` says.
fn write(
    driver: &mut Driver,
    seat: SeatId,
    vault: &VaultClient,
    user: &str,
    kept: &Kept,
    to: usize,
    writes: usize,
) -> Result<Option<Change>, String> {
    if kept.chosen() == Some(to) {
        return Ok(None);
    }
    let mut next = match &kept.read {
        Read::Nothing => HomeSettings::default(),
        Read::Known(record) => record.clone(),
        Read::Later(_) => return Err(NEWER.to_string()),
    };
    next.appearance = Some(LOOKS[to]);
    let plain = record::set(next.clone()).map_err(|refused| not_saved(&refused))?;
    let sealed = vaulted(vault, user, false, plain)?;
    let pending = ask(driver, seat, WRITE, psio::to_pssz(&(sealed, kept.was)))?;
    Ok(Some(Change {
        pending,
        awaited: Awaited::Write(next),
        over: kept.clone(),
        to,
        writes,
    }))
}

/// THE ANSWER TO A QUESTION, once it has come (none while it has not): the
/// packed result, or the refusal in a person's words.
pub fn answer(driver: &mut Driver, pending: Pending) -> Option<Result<Vec<u8>, String>> {
    let message = driver.own_answer(pending.0)?;
    if message.method != ERROR {
        return Some(Ok(message.body));
    }
    let refusal =
        psio::from_pssz::<String>(&message.body).unwrap_or_else(|_| NO_REASON.to_string());
    // (Home's plugin's own kind for an account that lets Home keep no files.)
    let no_folder = refusal
        .strip_prefix(home_client_api::NO_FOLDER)
        .is_some_and(|rest| rest.starts_with(": "));
    Some(Err(match no_folder {
        true => NO_PLACE.to_string(),
        // (A refusal of one of the contract's kinds, as a transaction's that found no
        // fuel: the sentence without its kind.)
        false => failure_parts(&refusal).1.to_string(),
    }))
}

/// An appearance (which of [`APPEARANCES`]) as Home's Settings names it:
/// Dark, Auto, Light.
pub fn named(which: usize) -> &'static str {
    NAMED[which]
}

/// Home's client plugin under the driver's broker (started now, unless
/// another module's call started it).
fn join(driver: &mut Driver) -> anyhow::Result<()> {
    if !driver.broker.has(HOME) {
        let running = driver.apps.plugin(HOME)?.start()?;
        driver.broker.add_plugin(HOME, Box::new(running));
    }
    driver.settle();
    Ok(())
}

/// One question to Home's plugin, AS HOME'S OWN VIEW (the plugin answers
/// its settings to no other caller), for the terminal `seat`.
fn ask(driver: &mut Driver, seat: SeatId, method: &str, body: Vec<u8>) -> Result<Pending, String> {
    driver
        .ask_as_the_dock(seat, HOME, method, body)
        .map(Pending)
        .map_err(|why| failure_parts(&why).1.to_string())
}

/// THE VAULT, THROUGH THE SHELL'S ONE DOOR: `data` sealed, or what was
/// sealed opened, as the dock's app and under the name of its settings.
/// A vault that cannot says why in the sentences clpsi has for it.
fn vaulted(vault: &VaultClient, user: &str, open: bool, data: Vec<u8>) -> Result<Vec<u8>, String> {
    let call = AppSealCall::of_the_shell(user, HOME, open, FILE, data)
        .map_err(|why| failure_parts(&why).1.to_string())?;
    vault.app_sealed(&call).map_err(|error| {
        let error = format!("{error:#}");
        if open && (error.starts_with(fault::NOT_THIS) || error.starts_with(fault::BAD)) {
            return DOES_NOT_OPEN.to_string();
        }
        failure_parts(&appkeys::refusal(user, &error)).1.to_string()
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::config::Home;
    use crate::driver::tests::{a_driver_at, OwnHome};
    use psibase_broker::broker::ModuleIo;
    use psibase_client_plugin::envelope::{view_address, Envelope, CANCEL, HOST, OK};
    use psibase_client_plugin::settings::Record;
    use psibase_client_plugin::{AccountNumber, CONTRACT_STREAMS};
    use std::cell::RefCell;
    use std::collections::{BTreeMap, VecDeque};
    use std::rc::Rc;

    /// HOME'S CLIENT PLUGIN, PLAYED: the two methods of its settings for a
    /// file more than one writer changes, as
    /// packages/user/Home/client-plugin answers them with Files behind it.
    /// It holds the file's bytes, answers Home's own view and nobody else
    /// (as that plugin does), writes only while the file is what the writer
    /// named (as the chain decides it), and writes down every request it is
    /// delivered. A request the host says nobody waits for any more, it
    /// does not do.
    #[derive(Clone, Default)]
    pub(crate) struct PlayedHome {
        file: Rc<RefCell<Option<Vec<u8>>>>,
        /// Each request: who asked, and what.
        asked: Rc<RefCell<Vec<String>>>,
        /// What a write is answered with, where it is not done.
        refuses: Rc<RefCell<Option<String>>>,
        /// What other writers put in the file's place, one after each read
        /// that is answered from now on.
        others: Rc<RefCell<VecDeque<Vec<u8>>>>,
        /// What one of the two methods is answered from now on, by a plugin
        /// that is not this build's: the method, the kind of answer, and
        /// its body.
        says: Rc<RefCell<Option<(&'static str, &'static str, Vec<u8>)>>>,
        /// Whether it waits for now, and the requests it has not done yet.
        slow: Rc<RefCell<bool>>,
        held: Rc<RefCell<Vec<Envelope>>>,
        /// While it waits: the oldest of them is done now all the same.
        one: Rc<RefCell<bool>>,
    }

    /// A file's id as Files gives it: of its bytes, and of nothing else.
    fn id_of(bytes: &[u8]) -> [u8; 36] {
        use sha2::{Digest, Sha256};
        let mut id = [0u8; 36];
        id[..4].copy_from_slice(&[1, 0x55, 0x12, 0x20]);
        id[4..].copy_from_slice(&Sha256::digest(bytes));
        id
    }

    impl PlayedHome {
        pub(crate) fn keeps(&self, bytes: Vec<u8>) {
            *self.file.borrow_mut() = Some(bytes);
        }
        pub(crate) fn file(&self) -> Option<Vec<u8>> {
            self.file.borrow().clone()
        }
        pub(crate) fn asked(&self) -> Vec<String> {
            self.asked.borrow().clone()
        }
        /// From now on a write is refused in these words (none: it is done).
        pub(crate) fn refuses_a_write(&self, why: Option<&str>) {
            *self.refuses.borrow_mut() = why.map(str::to_string);
        }
        /// ANOTHER WRITER: when the next read has been answered, the file
        /// is these bytes (called again: after the read after that).
        pub(crate) fn another_writes_after_the_read(&self, bytes: Vec<u8>) {
            self.others.borrow_mut().push_back(bytes);
        }
        /// From now on `method` is answered this, whatever is asked, and
        /// nothing is done for it.
        pub(crate) fn answers_only(&self, method: &'static str, kind: &'static str, body: &[u8]) {
            *self.says.borrow_mut() = Some((method, kind, body.to_vec()));
        }
        /// From now on it does and answers nothing until
        /// [`PlayedHome::answers`]: as a plugin that waits for the network.
        pub(crate) fn takes_its_time(&self) {
            *self.slow.borrow_mut() = true;
        }
        /// It does what it was asked meanwhile, and waits no more.
        pub(crate) fn answers(&self, driver: &mut Driver) {
            *self.slow.borrow_mut() = false;
            driver.broker.notify(HOME, "poke", Vec::new());
            driver.settle();
        }
        /// It waits no more, and does what it was asked meanwhile WHEN IT IS
        /// DELIVERED SOMETHING NEXT: for a test that does not hold the
        /// driver (the loop of a broker process does), where the next
        /// request of any terminal brings that about.
        pub(crate) fn waits_no_more(&self) {
            *self.slow.borrow_mut() = false;
        }
        /// It does the oldest of what it was asked meanwhile, and goes on
        /// waiting.
        pub(crate) fn answers_one(&self, driver: &mut Driver) {
            *self.one.borrow_mut() = true;
            driver.broker.notify(HOME, "poke", Vec::new());
            driver.settle();
        }
    }

    impl ModuleIo for PlayedHome {
        fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
            let method = envelope.method.as_str();
            if envelope.in_reply_to.is_none() && envelope.from == HOST && method == CANCEL {
                let over: u64 = psio::from_pssz(&envelope.body)?;
                self.held.borrow_mut().retain(|held| held.request != over);
            }
            if envelope.in_reply_to.is_none() && [READ, WRITE].contains(&method) {
                self.asked
                    .borrow_mut()
                    .push(format!("{} {method}", envelope.from));
                self.held.borrow_mut().push(envelope.clone());
            }
            if *self.slow.borrow() {
                let oldest = self.one.replace(false) && !self.held.borrow().is_empty();
                let held = oldest.then(|| self.held.borrow_mut().remove(0));
                return held.iter().map(|request| self.done(request)).collect();
            }
            let held = std::mem::take(&mut *self.held.borrow_mut());
            held.iter().map(|request| self.done(request)).collect()
        }
        /// (Of the contract whose modules are told that a request is over.)
        fn contract(&self) -> u32 {
            CONTRACT_STREAMS
        }
    }

    impl PlayedHome {
        /// What Home's plugin does for one request, and its answer.
        fn done(&self, envelope: &Envelope) -> anyhow::Result<Envelope> {
            let answer = |method: &str, body: Vec<u8>| Envelope {
                instance: envelope.instance,
                in_reply_to: Some(envelope.request),
                method: method.to_string(),
                body,
                ..Envelope::default()
            };
            let refused = |why: &str| answer(ERROR, psio::to_pssz(&why.to_string()));
            if envelope.from != view_address(HOME) {
                return Ok(refused("this is for the dock's own page"));
            }
            if let Some((method, kind, body)) = self.says.borrow().clone() {
                if envelope.method == method {
                    return Ok(answer(kind, body));
                }
            }
            if envelope.method == READ {
                let file = self.file().map(|bytes| SettingsFile {
                    id: id_of(&bytes),
                    bytes,
                });
                if let Some(theirs) = self.others.borrow_mut().pop_front() {
                    self.keeps(theirs);
                }
                return Ok(answer(OK, psio::to_pssz(&file)));
            }
            if let Some(why) = self.refuses.borrow().as_deref() {
                return Ok(refused(why));
            }
            let (bytes, was): (Vec<u8>, Option<[u8; 36]>) = psio::from_pssz(&envelope.body)?;
            let now = self.file().map(|bytes| id_of(&bytes));
            let said = match now == was {
                true => {
                    let id = id_of(&bytes);
                    self.keeps(bytes);
                    SettingsWrite::Written(id)
                }
                false => SettingsWrite::Changed(now),
            };
            Ok(answer(OK, psio::to_pssz(&said)))
        }
    }

    /// A terminal of `user` (empty: nobody's) with Home's plugin played,
    /// and a vault of the test's own: unlocked, and holding nothing of the
    /// account yet.
    pub(crate) struct Scene {
        pub(crate) driver: Driver,
        pub(crate) vault: VaultClient,
        pub(crate) home: PlayedHome,
        /// The plugin of the app `shop`, played: for what an app's plugin
        /// does beside the settings (a question it has the person asked).
        pub(crate) shop: crate::views::tests::Fake,
        user: String,
        _dir: OwnHome,
    }

    fn scene(name: &str, user: &str) -> Scene {
        scene_of(name, user, false)
    }

    /// The same; `attached`: the driver is a broker process's, and the
    /// terminal is attached to it as its terminal 1 (else it is the one
    /// terminal, 0, of a clpsi with a broker of its own). The driver's own
    /// vault is the scene's.
    pub(crate) fn scene_of(name: &str, user: &str, attached: bool) -> Scene {
        let dir =
            std::env::temp_dir().join(format!("clpsi-settings-test-{}-{name}", std::process::id()));
        scene_at(dir, user, attached, attached)
    }

    /// The same on the directory `dir`; `terminal`: the terminal 1 is
    /// attached to the broker process's driver (else nobody is yet: the
    /// loop of a broker process attaches those that come).
    fn scene_at(dir: std::path::PathBuf, user: &str, attached: bool, terminal: bool) -> Scene {
        let (mut driver, shop, own) = a_driver_at(dir.clone(), attached, user, "shop");
        if terminal {
            driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        }
        let home = PlayedHome::default();
        assert!(driver.broker.add_plugin(HOME, Box::new(home.clone())));
        driver.settle();
        let vault = VaultClient::of_a_test(&Home(dir));
        driver.with_vault(vault.clone());
        Scene {
            driver,
            vault,
            home,
            shop,
            user: user.to_string(),
            _dir: own,
        }
    }

    /// Alice's terminal, whose vault was handed her secret at a sign-in
    /// through the browser: it seals and opens what is hers.
    fn alices(name: &str) -> Scene {
        alices_of(name, false)
    }

    pub(crate) fn alices_of(name: &str, attached: bool) -> Scene {
        with_her_secret(scene_of(name, "alice", attached))
    }

    /// ALICE'S BROKER PROCESS BEFORE A TERMINAL CAME TO IT, on the home
    /// `dir` (the test's own: the path of a socket in it has a small
    /// bound): the driver is a broker process's, and its loop attaches the
    /// terminals that come.
    pub(crate) fn alices_process_at(dir: std::path::PathBuf) -> Scene {
        with_her_secret(scene_at(dir, "alice", true, false))
    }

    /// The scene's vault is handed alice's secret, as at a sign-in through
    /// the browser.
    fn with_her_secret(scene: Scene) -> Scene {
        use p256::pkcs8::EncodePrivateKey;
        let key = p256::SecretKey::from_slice(&[7; 32])
            .unwrap()
            .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
            .unwrap()
            .to_string();
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let handed = format!(
            r#"{{"chain":"{}","account":"{}","secret":"{}"}}"#,
            hex(&[0xc4; 32]),
            psibase::AccountNumber::from_exact("alice").unwrap().value,
            hex(&[1; 32])
        );
        scene
            .vault
            .take_in("alice", &key, "a passphrase", &handed)
            .unwrap();
        scene
    }

    /// HOME'S VECTORS FILE (the record's fixture, beside Home's interface
    /// crate): the bytes of its line `name`, a record as Home packs it.
    pub(crate) fn vector(name: &str) -> Vec<u8> {
        let lines =
            include_str!("../../../packages/user/Home/client-plugin/api/settings-vectors.txt");
        let line = lines
            .lines()
            .find(|line| line.split(' ').next() == Some(name))
            .unwrap_or_else(|| panic!("Home's vectors file has no line `{name}`"));
        let hex = line.rsplit(' ').next().unwrap();
        (0..hex.len() / 2)
            .map(|at| u8::from_str_radix(&hex[2 * at..2 * at + 2], 16).unwrap())
            .collect()
    }

    /// The record of a line of Home's vectors file that this build knows
    /// whole.
    fn record_of(name: &str) -> HomeSettings {
        record::get::<HomeSettings>(&vector(name))
            .unwrap()
            .known()
            .unwrap()
    }

    /// A record's bytes.
    fn bytes_of(record: HomeSettings) -> Vec<u8> {
        record::set(record).unwrap()
    }

    /// The bytes of the record of the line `name` of Home's vectors file
    /// with the appearance `which` of [`APPEARANCES`] in it, and every
    /// other member as it is.
    pub(crate) fn with_appearance(name: &str, which: usize) -> Vec<u8> {
        bytes_of(HomeSettings {
            appearance: Some(LOOKS[which]),
            ..record_of(name)
        })
    }

    impl Scene {
        /// For a test that hands the driver on (to a terminal's session):
        /// the driver, Home's played plugin, and the home's directory,
        /// which is the test's until it ends.
        pub(crate) fn parts(self) -> (Driver, PlayedHome, OwnHome) {
            (self.driver, self.home, self._dir)
        }
        /// The same for a test that asks afterwards what is kept: with what
        /// is alice's in place of the plugin alone.
        pub(crate) fn hers(self) -> (Driver, Hers, OwnHome) {
            let hers = Hers {
                vault: self.vault,
                home: self.home,
            };
            (self.driver, hers, self._dir)
        }
        /// The command, with `word` after `clpsi settings appearance`
        /// (none: `clpsi settings`). It ends without a network: the played
        /// plugin answers at once.
        async fn says(&mut self, word: Option<&str>) -> Said {
            let who = Who {
                user: self.user.clone(),
                api: "https://node.example/".to_string(),
                chain: "0123456789abcdef".repeat(4),
            };
            let limit = std::time::Duration::from_secs(60);
            tokio::time::timeout(limit, run(&mut self.driver, &self.vault, &who, word))
                .await
                .expect("the command ends")
        }
        /// `plain` as the vault seals it for the dock's app under `name`.
        pub(crate) fn sealed_as(&self, name: &str, plain: &[u8]) -> Vec<u8> {
            sealed_by(&self.vault, name, plain)
        }
        /// `plain` as the vault seals it as the dock's settings.
        pub(crate) fn sealed(&self, plain: &[u8]) -> Vec<u8> {
            self.sealed_as("preferences", plain)
        }
        /// Home's plugin keeps the record of the line `name` of Home's
        /// vectors file, sealed as the dock's settings.
        pub(crate) fn keeps(&self, name: &str) {
            self.keeps_plain(&vector(name));
        }
        /// Home's plugin keeps `plain`, sealed as the dock's settings.
        pub(crate) fn keeps_plain(&self, plain: &[u8]) {
            self.home.keeps(self.sealed(plain));
        }
        /// What the file Home's plugin keeps opens to, as the dock's settings.
        pub(crate) fn kept(&self) -> Result<Vec<u8>, String> {
            opened_by(&self.vault, &self.home)
        }
    }

    /// `plain` as `vault` seals it for the dock's app under `name`.
    fn sealed_by(vault: &VaultClient, name: &str, plain: &[u8]) -> Vec<u8> {
        let call = AppSealCall::of_the_shell("alice", "home", false, name, plain.to_vec());
        vault.app_sealed(&call.unwrap()).unwrap()
    }

    /// What the file Home's plugin keeps opens to under `vault`, as the
    /// dock's settings.
    fn opened_by(vault: &VaultClient, home: &PlayedHome) -> Result<Vec<u8>, String> {
        let sealed = home.file().ok_or("no file")?;
        let call = AppSealCall::of_the_shell("alice", "home", true, "preferences", sealed)?;
        vault.app_sealed(&call).map_err(|e| format!("{e:#}"))
    }

    /// WHAT IS ALICE'S IN A SCENE WHOSE DRIVER WAS HANDED ON
    /// ([`Scene::hers`]): her vault, and Home's played plugin.
    pub(crate) struct Hers {
        vault: VaultClient,
        pub(crate) home: PlayedHome,
    }

    impl Hers {
        /// Home's plugin keeps the record of the line `name` of Home's
        /// vectors file, sealed as the dock's settings.
        pub(crate) fn keeps(&self, name: &str) {
            self.home
                .keeps(sealed_by(&self.vault, "preferences", &vector(name)));
        }
        /// What the file Home's plugin keeps opens to, as the dock's settings.
        pub(crate) fn kept(&self) -> Result<Vec<u8>, String> {
            opened_by(&self.vault, &self.home)
        }
    }

    const WHO: &str = "signed in as alice on https://node.example/ (network 0123456789abcdef…)";
    /// What Home's plugin was asked, and by whom: one read, as Home's own view, a number of times.
    pub(crate) fn read(times: usize) -> Vec<String> {
        vec!["home/view settings_file".to_string(); times]
    }
    /// One read and then one write, each as Home's own view; a number of times.
    pub(crate) fn read_then_written(times: usize) -> Vec<String> {
        ["home/view settings_file", "home/view settings_write_if"]
            .repeat(times)
            .into_iter()
            .map(str::to_string)
            .collect()
    }
    /// Lines of Home's vectors file: a record with the one appearance and nothing else.
    pub(crate) const DARK: &str = "appearance-dark";
    pub(crate) const AUTO: &str = "appearance-auto";
    pub(crate) const LIGHT: &str = "appearance-light";
    /// A record a later build wrote: every member this build knows, the
    /// appearance Light, and one more member after them.
    pub(crate) const LATER: &str = "later";

    /// Home's plugin's own refusal of a write for an account that lets it keep no files.
    pub(crate) const NO_FOLDER_SAID: &str =
        "no-folder: the dock keeps no files for this account: its settings stay on this device";

    fn said(lines: &[&str], failed: Option<&str>) -> Said {
        Said {
            lines: lines.iter().map(|line| line.to_string()).collect(),
            failed: failed.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn the_appearance_shown_is_the_one_kept_and_nothing_is_written() {
        let mut alice = alices("shown");
        let mut shown = Vec::new();
        for line in [DARK, AUTO, LIGHT] {
            alice.keeps(line);
            shown.push(alice.says(None).await);
        }
        assert_eq!(
            shown,
            [
                said(&[WHO, "appearance: Dark", KEPT], None),
                said(&[WHO, "appearance: Auto", KEPT], None),
                said(&[WHO, "appearance: Light", KEPT], None)
            ]
        );
        assert_eq!(alice.home.asked(), read(3));
    }

    #[tokio::test]
    async fn where_nothing_was_chosen_that_is_said_and_no_default_is_shown() {
        // No file yet.
        let mut alice = alices("none");
        assert_eq!(
            alice.says(None).await,
            said(&[WHO, NOT_CHOSEN, NOT_KEPT_YET], None)
        );
        // A file in which other things were chosen, and no appearance.
        alice.keeps("media");
        assert_eq!(
            alice.says(None).await,
            said(&[WHO, NOT_CHOSEN, NOT_KEPT_YET], None)
        );
    }

    #[tokio::test]
    async fn a_change_writes_the_one_member_and_every_other_as_it_was_read() {
        // The record with the most in it that this build knows: its appearance is Light.
        let mut alice = alices("change");
        alice.keeps("fullest");
        let dark = alice.says(Some("DARK")).await;
        // One read and one write, each as Home's own view.
        assert_eq!(alice.home.asked(), read_then_written(1));
        // What was written opens as the dock's settings, and is the record that was there with the
        // one member changed.
        assert_eq!(alice.kept(), Ok(with_appearance("fullest", 0)));
        assert_eq!(dark, said(&[WHO, "appearance: Dark", KEPT], None));
        // From a record of the one member to the next: a line of Home's vectors file.
        alice.keeps(DARK);
        alice.says(Some("auto")).await;
        assert_eq!(alice.kept(), Ok(vector(AUTO)));
    }

    #[tokio::test]
    async fn the_first_choice_of_an_account_with_no_file_makes_the_record() {
        let mut written = Vec::new();
        for word in APPEARANCES {
            let mut alice = alices(&format!("first-{word}"));
            alice.says(Some(word)).await;
            written.push(alice.kept());
        }
        // (Each a line of Home's vectors file: what Home's page writes for the same choice.)
        assert_eq!(
            written,
            [Ok(vector(DARK)), Ok(vector(AUTO)), Ok(vector(LIGHT))]
        );
    }

    #[tokio::test]
    async fn the_appearance_that_is_kept_already_is_not_written_again() {
        let mut alice = alices("again");
        alice.keeps(DARK);
        let again = alice.says(Some("Dark")).await;
        assert_eq!((again.failed, alice.home.asked()), (None, read(1)));
    }

    #[tokio::test]
    async fn a_word_that_is_no_appearance_and_a_command_of_nobodys_ask_nothing() {
        let mut alice = alices("word");
        alice.keeps(DARK);
        let purple = alice.says(Some("purple")).await;
        assert_eq!(
            (purple, alice.home.asked()),
            (
                said(
                    &[],
                    Some("`purple` is not an appearance: dark, auto or light")
                ),
                Vec::<String>::new()
            )
        );
        let mut nobody = scene("nobody", "");
        let refused = nobody.says(Some("dark")).await;
        assert_eq!(
            (refused, nobody.home.asked()),
            (said(&[], Some(NOBODY)), Vec::<String>::new())
        );
    }

    #[tokio::test]
    async fn a_vault_that_cannot_open_the_settings_says_which_and_no_appearance_is_shown_or_written(
    ) {
        // Locked: `clpsi settings` shows no appearance, and a choice is not written.
        let mut alice = alices("locked");
        alice.keeps(DARK);
        alice.vault.lock_now().unwrap();
        assert_eq!(
            (alice.says(None).await, alice.home.asked()),
            (said(&[WHO], Some(crate::lock::LOCKED)), read(1))
        );
        assert_eq!(
            (alice.says(Some("light")).await, alice.home.asked()),
            (said(&[WHO], Some(crate::lock::LOCKED)), read(2))
        );
        // A vault that was never handed the account's secret (the sign-in was with a key's file).
        let mut by_file = scene("by-file", "alice");
        by_file.home.keeps(b"sealed where the secret is".to_vec());
        let not_held = "this terminal's vault does not hold the key roots of alice: they are kept in its memory only, from a sign-in through the browser until the vault stops. Sign in through the browser again (`clpsi`, then Sign in with the browser)";
        assert_eq!(
            (by_file.says(Some("light")).await, by_file.home.asked()),
            (said(&[WHO], Some(not_held)), read(1))
        );
    }

    /// The record's word for a refusal that is psio's, with psio's own
    /// reason in it (which is psio's to word).
    fn psios(refused: Option<Refused>) -> String {
        match refused {
            Some(Refused::Pssz(why)) => format!("not valid ({why})"),
            other => panic!("not a refusal of psio's: {other:?}"),
        }
    }

    /// What Home's plugin was asked since the test began, and whether the file is still what it was.
    fn left(alice: &Scene, was: &Option<Vec<u8>>) -> (Vec<String>, bool) {
        (alice.home.asked(), alice.home.file() == *was)
    }

    #[tokio::test]
    async fn settings_that_do_not_open_are_said_so_and_left() {
        let mut alice = alices("left");
        // Sealed for the dock under another name: it does not open as its settings.
        alice.home.keeps(alice.sealed_as("another", &vector(DARK)));
        let was = alice.home.file();
        assert_eq!(
            (alice.says(Some("light")).await, left(&alice, &was)),
            (said(&[WHO], Some(DOES_NOT_OPEN)), (read(1), true))
        );
        // Not sealed data at all.
        alice.home.keeps(b"not sealed".to_vec());
        let was = alice.home.file();
        assert_eq!(
            (alice.says(Some("light")).await, left(&alice, &was)),
            (said(&[WHO], Some(DOES_NOT_OPEN)), (read(2), true))
        );
    }

    #[tokio::test]
    async fn settings_that_are_no_record_of_this_builds_are_said_so_in_the_records_word_and_left() {
        let mut alice = alices("no-record");
        let mut heard = Vec::new();
        let files = [
            // Another version's record: a newer one's, and one from before this.
            vec![3, 0, 2, 3, 0, 0],
            vec![3, 0, 0, 3, 0, 0],
            // One byte more than a record is at most.
            vec![0; <HomeSettings as Record>::MOST + 1],
            // This version's, with an appearance that is none of the three.
            vec![3, 0, 1, 3, 0, 3],
            // The text Home's page wrote before the record.
            br#"{"v":1,"at":1766361600000,"values":{"appearance":"dark"}}"#.to_vec(),
        ];
        for plain in &files {
            alice.keeps_plain(plain);
            let was = alice.home.file();
            let said = alice.says(Some("light")).await;
            heard.push((
                said.lines,
                said.failed.unwrap_or_default(),
                left(&alice, &was),
            ));
        }
        let mut times = 0;
        let mut left_as = |what: &str| {
            times += 1;
            (
                vec![WHO.to_string()],
                format!("what your Files keep as Home's settings is {what}. It is left as it is: nothing is shown and nothing is written"),
                (read(times), true),
            )
        };
        assert_eq!(
            heard,
            [
                left_as("written by a newer version (2; this one knows 1)"),
                left_as("written by another version (0; this one knows 1)"),
                left_as("too large (65536 bytes; at most 65535)"),
                left_as(&psios(record::get::<HomeSettings>(&files[3]).err())),
                left_as(&psios(record::get::<HomeSettings>(&files[4]).err())),
            ]
        );
    }

    #[tokio::test]
    async fn what_homes_plugin_refuses_is_said_in_a_persons_words() {
        // The account lets Home keep no files (Home's plugin's own refusal of the write).
        let mut alice = alices("refused");
        alice.keeps(DARK);
        alice.home.refuses_a_write(Some(NO_FOLDER_SAID));
        assert_eq!(
            alice.says(Some("light")).await,
            said(&[WHO], Some(NO_PLACE))
        );
        // No fuel for the write's transaction (the terminal's own sentence for it, as the plugin is told it).
        alice.home.refuses_a_write(Some("out-of-fuel: alice is out of fuel: the network bills every transaction, and nothing is left to pay for this one"));
        assert_eq!(
            alice.says(Some("light")).await,
            said(&[WHO], Some("alice is out of fuel: the network bills every transaction, and nothing is left to pay for this one"))
        );
    }

    #[tokio::test]
    async fn a_plugin_that_answers_what_is_no_answer_is_said_so_and_nothing_is_taken_for_written() {
        let mut alice = alices("other-build");
        alice.keeps(DARK);
        // A refusal that is no text.
        alice.home.answers_only(READ, ERROR, &[0xff, 0xfe]);
        assert_eq!(alice.says(None).await, said(&[WHO], Some(NO_REASON)));
        // A read answered with what is no file.
        alice.home.answers_only(READ, OK, &[7]);
        assert_eq!(alice.says(None).await, said(&[WHO], Some(NO_FILE_ANSWER)));
        // A write answered with what says neither that it was written nor that it was not.
        alice.home.answers_only(WRITE, OK, &[7]);
        assert_eq!(
            alice.says(Some("light")).await,
            said(&[WHO], Some(NO_WRITE_ANSWER))
        );
    }

    /// The other writer's record: what was read with something else changed in it.
    fn with_media(record: HomeSettings) -> HomeSettings {
        HomeSettings {
            media: record_of("media").media,
            ..record
        }
    }

    #[tokio::test]
    async fn a_choice_made_while_another_writer_changed_the_file_keeps_both_changes() {
        // The page on another device read the same file, and writes another member of it between
        // this terminal's read and its write.
        let mut alice = alices("both");
        alice.keeps(DARK);
        let theirs = with_media(record_of(DARK));
        alice
            .home
            .another_writes_after_the_read(alice.sealed(&bytes_of(theirs.clone())));
        let light = alice.says(Some("light")).await;
        // Both changes are in the file: after the write that was not taken, the file read again,
        // and the one write over what was there then.
        assert_eq!(
            (alice.kept(), light, alice.home.asked()),
            (
                Ok(bytes_of(HomeSettings {
                    appearance: Some(Appearance::Light),
                    ..theirs
                })),
                said(&[WHO, "appearance: Light", KEPT], None),
                read_then_written(2)
            )
        );
    }

    #[tokio::test]
    async fn where_the_other_writer_chose_the_same_nothing_more_is_written() {
        let mut alice = alices("same");
        alice.keeps(DARK);
        let theirs = alice.sealed(&bytes_of(with_media(record_of(LIGHT))));
        alice.home.another_writes_after_the_read(theirs.clone());
        let light = alice.says(Some("light")).await;
        assert_eq!(
            (light, alice.home.asked(), alice.home.file()),
            (
                said(&[WHO, "appearance: Light", KEPT], None),
                [read_then_written(1), read(1)].concat(),
                Some(theirs)
            )
        );
    }

    #[tokio::test]
    async fn after_three_writes_that_were_not_taken_it_is_said_and_nothing_was_written() {
        let mut alice = alices("three");
        alice.keeps(DARK);
        // Somebody else writes after each read: another member each time.
        let others = ["reach", "media", "asks"].map(|line| alice.sealed(&vector(line)));
        for theirs in &others {
            alice.home.another_writes_after_the_read(theirs.clone());
        }
        let light = alice.says(Some("light")).await;
        // (The file is the last other writer's, byte for byte.)
        assert_eq!(
            (light, alice.home.asked(), alice.home.file().as_ref()),
            (
                said(&[WHO], Some("not changed: what your Files keep as Home's settings was changed from somewhere else each of the 3 times this was written. Nothing was written: choose again")),
                read_then_written(3),
                Some(&others[2])
            )
        );
    }

    #[tokio::test]
    async fn what_a_later_build_wrote_is_shown_as_far_as_known_and_is_not_changed_from_here() {
        let mut alice = alices("later");
        let mut heard = Vec::new();
        // A member after those this build knows; a member more inside a folder of the launcher.
        for line in [LATER, "later-folder"] {
            alice.keeps(line);
            let was = alice.home.file();
            let shown = alice.says(None).await;
            let refused = alice.says(Some("dark")).await;
            // (The appearance that is kept already asks for no write: nothing is refused.)
            let same = alice.says(Some("light")).await;
            heard.push((shown, refused, same, left(&alice, &was)));
        }
        let light = || said(&[WHO, "appearance: Light", KEPT], None);
        let each = |times: usize| {
            let refused = said(&[WHO], Some(NEWER));
            (light(), refused, light(), (read(times), true))
        };
        assert_eq!(heard, [each(3), each(6)]);
    }

    #[tokio::test]
    async fn a_later_builds_record_found_at_the_second_read_is_left_too() {
        let mut alice = alices("later-between");
        alice.keeps(DARK);
        let theirs = alice.sealed(&vector(LATER));
        alice.home.another_writes_after_the_read(theirs.clone());
        // (Chosen: Auto. The later build's record says Light.)
        let auto = alice.says(Some("auto")).await;
        assert_eq!(
            (auto, alice.home.asked(), alice.home.file()),
            (
                said(&[WHO], Some(NEWER)),
                [read_then_written(1), read(1)].concat(),
                Some(theirs)
            )
        );
    }

    /// A record without an appearance that is exactly as large as a record
    /// may be: hosts refused, app after app, sixteen to an app.
    fn full() -> HomeSettings {
        let most = <HomeSettings as Record>::MOST;
        let of = |hosts: &[usize]| HomeSettings {
            hosts_refused: Some(
                hosts
                    .chunks(16)
                    .enumerate()
                    .map(|(app, hosts)| {
                        let app = AccountNumber {
                            value: app as u64 + 1,
                        };
                        (app, hosts.iter().map(|n| "h".repeat(*n)).collect())
                    })
                    .collect::<BTreeMap<AccountNumber, Vec<String>>>(),
            ),
            ..HomeSettings::default()
        };
        let size = |hosts: &[usize]| bytes_of(of(hosts)).len();
        let mut hosts: Vec<usize> = Vec::new();
        loop {
            // One host more: of the length that fills the record, or of the longest a host is
            // (with room left for the next host's own bytes, which are fewer than 64).
            hosts.push(0);
            let room = most - size(&hosts);
            let last = hosts.len() - 1;
            if room <= 253 {
                hosts[last] = room;
                return of(&hosts);
            }
            hosts[last] = 253.min(room - 64);
        }
    }

    #[tokio::test]
    async fn a_record_that_is_full_does_not_take_the_choice_and_is_left() {
        let mut alice = alices("full");
        let full = full();
        let bytes = bytes_of(full.clone());
        alice.keeps_plain(&bytes);
        let was = alice.home.file();
        // (What psio says of the record with one member more in it.)
        let why = psios(
            record::set(HomeSettings {
                appearance: Some(Appearance::Dark),
                ..full
            })
            .err(),
        );
        assert_eq!(
            (
                bytes.len(),
                alice.says(Some("dark")).await,
                left(&alice, &was)
            ),
            (
                65535,
                said(
                    &[WHO],
                    Some(&format!(
                        "not changed: Home's settings could not be saved: {why}"
                    ))
                ),
                (read(1), true)
            )
        );
    }

    /// A FULL RECORD, SEALED, IS NO MORE THAN THE DOCK'S PLUGIN TAKES
    /// (`home_client_api::MAX_SETTINGS`, which is from the record's cap
    /// and the vault's bound for a sealed thing). And what the vault makes
    /// of it today: the bytes and the 16 of its seal as hex, in 68 bytes
    /// of wrapping.
    #[tokio::test]
    async fn a_full_record_sealed_is_no_more_than_the_docks_plugin_takes() {
        let alice = alices("full-sealed");
        let sealed = alice.sealed(&bytes_of(full()));
        assert_eq!(
            (sealed.len(), sealed.len() <= home_client_api::MAX_SETTINGS),
            (2 * (65_535 + 16) + 68, true)
        );
    }
}
