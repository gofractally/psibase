//! The Teams client plugin. There is no Teams service: this is all of the
//! app's logic, and it runs on the person's own device.
//!
//! WHAT IT KEEPS, AND WHERE (all in the signed-in person's own files, under
//! this app's folder, through the Files app's plugin):
//!
//!   own              the teams the person is in, each with its secret, and
//!                    what they saved: a box to the person's own key in this
//!                    app, which only their vault opens
//!   t/<team>/<n>     what the person did in the team (channels made,
//!                    people invited, messages, edits, reactions), in parts
//!                    0, 1, 2…: each sealed with the team's secret. Only
//!                    the last part is ever stored again (`parts`), so a
//!                    message costs the same however much was said before
//!   d/<team>/<peer>/<n>  what the person wrote to one teammate, in parts
//!                    the same way: sealed with a secret of its own, which
//!                    is boxed in each part for the teammate's key in this
//!                    app and for the person's own
//!   f/<team>/<id>    a picture: sealed with the team's secret
//!   i/<account>      invitations to that account: each a box only that
//!                    account's vault opens (the team's id, name and secret)
//!
//! ON THE DEVICE, and nowhere else: how far the person has read each
//! conversation ([`kept::Marks`]). The plugin keeps it; a view says what the
//! person is looking at (`mark_read`) and keeps nothing of it.
//!
//! ON THE DEVICE TOO, so that a start reads from the files only what
//! changed: the stored bytes of the parts and pictures that were read
//! ([`kept`]). BOTH ARE SEALED IN THE SHARED STORE (`device_store`): the
//! device's tables say nothing in the clear. WHETHER A KEPT PART IS STILL
//! WHAT ITS OWNER STORES is asked of Files without reading it: the id of
//! a member's folder says that nothing under it changed, and where it is
//! another the folder's list says which parts did ([`read_file`]). A
//! FOLDER IS LISTED WITH ITS OWN ID, from one read of it (Files'
//! `app_folder`, `app_folder_of`), and what is read by a list is held
//! under the id that came with that list ([`listing`]).
//!
//! WHAT WAITS FOR THE PERSON, for the app's icon: [`badge`].
//!
//! HOW LONG A CONVERSATION KEEPS ITS MESSAGES is said in the conversation
//! itself (an entry of the member who may say so: `fold::KEEP`). Every
//! reader leaves out what is older; each member's own app takes its own
//! out of its own files: from the part it stores anyway when the person
//! writes, and from full parts (and their pictures) only when the person
//! presses for it (`free_space`), since that takes transactions of its
//! own. Nobody can take anything out of another member's files.
//!
//! A member reads the other members' `t/<team>/<n>` (`app_read_of`). Nothing is
//! signed beyond the transaction that stores a file: a file is in its
//! owner's files because its owner put it there.
//!
//! The plugin holds the team secrets in memory while it runs; they are what
//! membership is. The person's own key never comes here: the vault opens
//! boxes (`host::app_decap`).

pub mod badge;
pub mod fold;
pub mod kept;
pub mod live;
pub mod query;

pub use teams_client_api as api;

use api::{
    events, ApiHandler, Channel, Found, History, Line, NewMessage, Person, Session, Team, TeamRef,
    Thread, Unread,
};
use device_store::parts::{self, Part};
use device_store::Secret;
use fold::{Entry, Stored, StoredChannel, StoredDirect, StoredPicture};
use ipfs_client_api::apps as files;
use kept::Id;
use key_roots_client_api as keys;
use psibase_client_plugin::{self as pcp, envelope, host, kind, rt, Error, Notify, Remote, Result};
use psio::{PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

struct Teams;

const OWN_FILE: &str = "own";
/// What a team's first channel is.
const GENERAL: &str = "general";
/// The room asked of Files the first time something is stored.
const QUOTA: u64 = 16 * 1024 * 1024;
const INVITE_CONTEXT: &[u8] = b"teams/1/invite";
const DIRECT_CONTEXT: &[u8] = b"teams/1/direct-key";
const OWN_CONTEXT: &[u8] = b"teams/1/own";
/// How a call and a field fail for a team the person is not in.
const NOT_IN_TEAM: &str = "you are not in that team";
/// How a call and a field fail for a conversation with an account that is no teammate's.
const NOT_A_TEAMMATE: &str = "that is not a teammate";

/// A team the person is in.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
struct Joined {
    id: String,
    name: String,
    secret: Vec<u8>,
    /// The members known when the person joined (their inviter among them).
    members: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
struct Own {
    v: u32,
    teams: Vec<Joined>,
    saved: Vec<String>,
}

/// What an invitation says, inside its box.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
struct Invite {
    team: String,
    name: String,
    secret: Vec<u8>,
    members: Vec<String>,
}

/// A box for an account, with what its vault needs to open it: the kind of
/// key it was sealed to (`key_roots::key_kind`) and that key.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
struct Boxed {
    kind: u8,
    key: Vec<u8>,
    sealed: Vec<u8>,
}

/// A part of what a person wrote to one teammate: the file `d/<team>/<peer>/<n>`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
struct DirectFile {
    v: u32,
    /// The file's secret, for the teammate.
    for_peer: Boxed,
    /// The same secret, for the writer: a box to their own key in this app.
    for_me: Boxed,
    body: Vec<u8>,
}

/// A part of a direct file, opened.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DirectPart {
    for_peer: Boxed,
    for_me: Boxed,
    secret: [u8; 32],
    /// `fold::CLOSED`: closed whatever its size.
    v: u32,
    entries: Vec<Entry>,
}

/// What is held of a team while the plugin runs: each member's file as it
/// was last read.
#[derive(Default)]
struct Held {
    /// Each member's parts, and all of them as one (`fold::whole`).
    parts: BTreeMap<String, Vec<Part<Stored, Id>>>,
    files: BTreeMap<String, Stored>,
    /// The id each member's folder of the team (`t/<team>`) had when
    /// their parts were read: while the folder has it, nothing under it
    /// changed. A member who is not here: it is not known (the person
    /// stored something there since, or the member could not be read).
    folders: BTreeMap<String, Id>,
    /// (whose file, to whom) -> its parts, and what they say.
    direct_parts: BTreeMap<(String, String), Vec<Part<DirectPart, Id>>>,
    /// (whose file, to whom) -> the id its folder (`d/<team>/<to>` in the
    /// writer's files) had when its parts were read: as `folders` of a
    /// member's file of the team.
    direct_folders: BTreeMap<(String, String), Id>,
    direct: BTreeMap<(String, String), Vec<Entry>>,
    unread_from: Vec<String>,
    /// THE TEAMMATES WHOSE CONVERSATION WITH THE PERSON COULD NOT BE ASKED
    /// ABOUT when it was last looked at, each by their account's number:
    /// what is held of it is shown, and may be behind. They are named with
    /// `unread_from` in what a view is told, until a look finds the
    /// conversation's folders answered for.
    behind: BTreeMap<u64, String>,
    /// HOW OFTEN WHAT IS HELD OF THE CONVERSATION WITH EACH TEAMMATE WAS
    /// CHANGED: by a read of it that ended, and by a storing of the
    /// person's own (counted where it ends: [`stored_direct`]). A read's
    /// answer is applied only where this is what it was when the read's
    /// question was asked ([`read_conversation_direct_now`]).
    direct_changes: BTreeMap<String, u64>,
    /// HOW OFTEN THE PERSON'S OWN FILE OF THE TEAM WAS STORED FROM HERE
    /// (counted when a storing ends: [`stored_own`]). A read of the team
    /// applies its answer only where this is what it was when the read
    /// began ([`read_team_now`]): else what it read of the person's file
    /// is older than what is held.
    own_changes: u64,
    /// THE ENTRIES THIS INSTANCE STORED ITSELF INTO THE PART IT LAST WROTE
    /// of the person's own file of the team (none) and of their file for
    /// each teammate, with that part's number ([`put_back`]). BESIDE what
    /// is held and never in it: a look makes what is held what the folder
    /// has.
    wrote: BTreeMap<Option<String>, (usize, Vec<Entry>)>,
    read: bool,
    /// How far each conversation was read, as the device holds it ([`kept::Marks`]).
    /// A conversation that is not here was not asked for yet.
    marks: BTreeMap<String, fold::Marks>,
}

#[derive(Default)]
struct State {
    /// WHOSE all of this is: the account that was signed in when it was
    /// begun (`signed_in`). Nothing is kept here for another.
    of: String,
    own: Option<Own>,
    /// The store on this device, once it is open ([`store`]): its secret,
    /// here and nowhere else.
    store: Option<Secret>,
    /// WHAT THE DEVICE KEPT OF THE MEMBERS' FILES when the store was
    /// opened, read then, once and whole (`kept::read`): a start finds
    /// here what it does not hold yet ([`held_file`]), and a file's rows
    /// are dropped from it once the file is held as it was read.
    kept: kept::Rows,
    held: BTreeMap<String, Held>,
    names: BTreeMap<String, String>,
    /// The first read of every team, for the badge (`badge::started`).
    first: badge::First,
    /// THE READS THAT FAILED, each with why, of what a live query lacked
    /// ([`query::Lack`]). Such a read is the failure of the fields that
    /// need it, and it is not tried again by itself: not until this is
    /// forgotten ([`forget_failures`]: a query is opened, or the person
    /// acts).
    failed: BTreeMap<query::Lack, String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// THE ACCOUNT THAT IS SIGNED IN, as the host says at its `login`: what
/// was held for another account is dropped, whole. An instance of the
/// plugin outlives an account, and nothing of one account's teams, their
/// secrets or their reading is the next one's.
fn signed_in(user: &str) {
    let another = STATE.with(|s| {
        let mut state = s.borrow_mut();
        let another = state.of != user;
        if another {
            *state = State {
                of: user.to_string(),
                ..State::default()
            };
        }
        another
    });
    if another {
        badge::account_changed();
        // (Every open query is answered again: for this account.)
        live::say();
    }
}

/// Whose what is held is.
fn held_of() -> String {
    STATE.with(|s| s.borrow().of.clone())
}

/// Changes what is held of a team FOR THE ACCOUNT `of`: the account that
/// was signed in when whatever is being kept was begun. Where another
/// account is signed in by now nothing is changed (what was read for the
/// account before is dropped), and the answer is none.
fn held_mut<T>(of: &str, team: &str, f: impl FnOnce(&mut Held) -> T) -> Option<T> {
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        if state.of != of {
            return None;
        }
        Some(f(state.held.entry(team.to_string()).or_default()))
    })
}

// ---- at most one read of a thing under way ----

/// What is read by at most one task at a time.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Reading {
    /// The person's own record.
    Own,
    /// Every member's file of a team.
    Team(String),
    /// The two files of the direct conversation with a teammate: (team, teammate).
    Direct(String, String),
    /// Everything that is held of a team, again ([`read_again`]).
    Again(String),
    /// The opening of the store on this device ([`store`]).
    Store,
}

/// A read, and the account it is for.
type Flight = (String, Reading);

thread_local! {
    /// The reads that are under way.
    static UNDER_WAY: RefCell<BTreeSet<Flight>> = const { RefCell::new(BTreeSet::new()) };
    /// Notified when a read is under way no more.
    static ENDED: pcp::Signal = pcp::Signal::new();
    /// How the last read of each thing ended; none: it was let go of
    /// before its end (whoever asked for it withdrew).
    static ENDED_AS: RefCell<BTreeMap<Flight, Option<Result<bool>>>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// The one read of a thing that is under way. However it goes (to its end,
/// or dropped with the task of a call that was withdrawn), it is under way
/// no more, how it ended is kept, and whoever waited for it is woken.
struct OneRead {
    what: Flight,
    ended: Option<Result<bool>>,
}

impl Drop for OneRead {
    fn drop(&mut self) {
        let _ = ENDED_AS.try_with(|ended| {
            ended
                .borrow_mut()
                .insert(self.what.clone(), self.ended.take())
        });
        let _ = UNDER_WAY.try_with(|under_way| under_way.borrow_mut().remove(&self.what));
        let _ = ENDED.try_with(pcp::Signal::notify_all);
    }
}

/// AT MOST ONE READ OF A THING IS UNDER WAY for an account. Whoever asks
/// for it while one is waits for that one, and its end is theirs (its
/// failure too); only where it was let go of before its end does the one
/// that waited read. Nothing here waits for a time, and nothing is tried
/// again.
async fn once<F>(what: Reading, read: impl FnOnce() -> F) -> Result<bool>
where
    F: std::future::Future<Output = Result<bool>>,
{
    let what: Flight = (held_of(), what);
    while UNDER_WAY.with(|under_way| under_way.borrow().contains(&what)) {
        ENDED.with(pcp::Signal::clone).wait().await;
        // (Another thing's read may have ended, or this one's and the next of it begun.)
        if UNDER_WAY.with(|under_way| under_way.borrow().contains(&what)) {
            continue;
        }
        if let Some(ended) = ENDED_AS.with(|ended| ended.borrow().get(&what).cloned().flatten()) {
            return ended;
        }
    }
    UNDER_WAY.with(|under_way| under_way.borrow_mut().insert(what.clone()));
    let mut one = OneRead { what, ended: None };
    let ended = read().await;
    one.ended = Some(ended.clone());
    ended
}

// ---- the storings of one file run one after another ----

/// A file of the person's own that a storing reads, changes and writes:
/// whose it is, and its path in their files (of a file that is stored in
/// parts: the folder of its parts).
type FileOf = (String, String);

thread_local! {
    /// The files that are being stored.
    static STORING: RefCell<BTreeSet<FileOf>> = const { RefCell::new(BTreeSet::new()) };
    /// Notified when a file is being stored no more.
    static STORED: pcp::Signal = pcp::Signal::new();
}

/// The one storing of a file that is under way in this instance. However
/// it goes (to its end, to a failure, or dropped with the task of a call
/// that was withdrawn), its turn is over and whoever waited for it is
/// woken. (A write of its that Files has not answered by then is not
/// waited for: where it lands later, it lies over what was stored since.)
struct Turn(FileOf);

impl Drop for Turn {
    fn drop(&mut self) {
        let _ = STORING.try_with(|storing| storing.borrow_mut().remove(&self.0));
        let _ = STORED.try_with(pcp::Signal::notify_all);
    }
}

/// THE STORINGS OF ONE FILE RUN ONE AFTER ANOTHER. THE RULE: every storing
/// that reads a file, changes it and writes it takes that file's turn
/// first. It stores the whole file (of a file in parts: the whole part)
/// in place of what is there, and Files is told nothing of what that was.
/// Two at once would each read the file as it was, and the one whose
/// write came last would write over what the other added: two messages
/// sent one right after the other, a message sent while space is freed,
/// two teams made at once, two invitations to one account. So a storing
/// takes the file's turn BEFORE it looks at what is held or stored of
/// the file, and keeps it until what it stored is held; one that comes
/// meanwhile waits for that, and so reads the file as the one before it
/// left it.
///
/// THE FILES: the person's own record ([`OWN_FILE`]), their file of a
/// team (`t/<team>`), their file for one teammate (`d/<team>/<teammate>`)
/// and the invitations to one account (`i/<account>`). (A picture's file
/// is written once, under an id of its own, and is never read to be
/// changed: it has no turn.)
///
/// WHAT A TURN DOES NOT STOP. ANOTHER DEVICE of the person's: only the
/// storings of this instance take turns, and two devices that store one
/// file at once still lose what one of them added. And A STORING THAT WAS
/// LET GO OF (or whose call the runtime failed unanswered) while its
/// write was on its way: its turn is over, and where that write lands
/// later it lies over what was stored since. Nothing here waits for a
/// time of its own: a storing whose write is not answered keeps the turn
/// until that call ends (the runtime fails a call that is not answered
/// in its time) or is let go of.
async fn turn(account: &str, file: String) -> Turn {
    let file: FileOf = (account.to_string(), file);
    while STORING.with(|storing| storing.borrow().contains(&file)) {
        STORED.with(pcp::Signal::clone).wait().await;
    }
    STORING.with(|storing| storing.borrow_mut().insert(file.clone()));
    Turn(file)
}

// ---- what a live query lacked (`query`, `live`) ----

/// Why the read of `lack` failed, where it did and that is not forgotten.
fn failure_of(lack: &query::Lack) -> Option<String> {
    STATE.with(|s| s.borrow().failed.get(lack).cloned())
}

/// The read of `lack` for the account `of` failed.
fn failed(of: &str, lack: query::Lack, why: &Error) {
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        if state.of == of {
            state.failed.insert(lack, why.to_string());
        }
    });
}

/// A QUERY WAS OPENED, OR THE PERSON ACTED: what could not be read is what
/// was not read, and whoever lacks it next reads.
fn forget_failures() {
    STATE.with(|s| s.borrow_mut().failed.clear());
}

/// A team the person is in, from their own record AS IT IS HELD.
fn held_joined(team: &str) -> Result<Joined> {
    STATE
        .with(|s| {
            let state = s.borrow();
            let own = state.own.as_ref()?;
            own.teams.iter().find(|t| t.id == team).cloned()
        })
        .ok_or_else(|| Error::new(NOT_IN_TEAM))
}

/// READS WHAT A LIVE QUERY LACKED, for the account `of`: once, as the call
/// of the field's name reads it. A read that fails is kept with why
/// ([`failure_of`]).
async fn read_lack(of: &str, lack: &query::Lack) {
    use query::Lack;
    let read: Result<()> = async {
        match lack {
            Lack::Own => own().await.map(|_| ()),
            Lack::Team(team) => ensure_read(&held_joined(team)?).await,
            Lack::Direct(team, peer) => read_conversation_direct(&held_joined(team)?, peer)
                .await
                .map(|_| ()),
            // (One teammate's that cannot be read stays unread and is kept as that: `read_directs`.)
            Lack::Directs(team) => {
                read_directs(&held_joined(team)?).await;
                Ok(())
            }
            Lack::Marks(team, conversation) => marks_of(of, team, conversation).await.map(|_| ()),
        }
    }
    .await;
    if let Err(why) = read {
        failed(of, lack.clone(), &why);
    }
}

fn files() -> files::api::Proxy<Remote> {
    files::api::Proxy(Remote::new(ipfs_client_api::SERVICE))
}

/// THE STORE ON THIS DEVICE, open: its secret, which the person's vault
/// opens ONCE for an account and which is held from then on, in memory
/// only. AT MOST ONE OPENING IS UNDER WAY ([`once`]): two at once could
/// each start the store over and lose the other's rows.
///
/// WHAT IT KEEPS OF THE MEMBERS' FILES IS READ AT THAT OPENING, once and
/// whole (`kept::read`: a page of the host's at a time), and held beside
/// the secret. A store that was made now keeps nothing and is not asked.
///
/// None: it is not open and cannot be opened now (the vault is locked;
/// or the plugin serves another app's request, for which the host opens
/// nothing: `device_store::secret`). Then nothing is read from the device
/// and nothing is kept there: everything is read from its owner's files,
/// as on a device that keeps nothing.
async fn store() -> Option<Secret> {
    loop {
        if let Some(secret) = STATE.with(|s| s.borrow().store.clone()) {
            return Some(secret);
        }
        let of = held_of();
        let opened = once(Reading::Store, || async {
            let opened = device_store::secret::open(kept::STORE, kept::wipe).await?;
            let rows = match opened.new {
                true => kept::Rows::new(),
                false => kept::read(&opened.secret).await,
            };
            STATE.with(|s| {
                let mut state = s.borrow_mut();
                if state.of == of {
                    state.store = Some(opened.secret);
                    state.kept = rows;
                }
            });
            Ok(true)
        })
        .await;
        // (Opened for the account that was signed in then, and for no other.)
        if opened.is_err() || held_of() != of {
            return None;
        }
    }
}
fn directory() -> keys::api::Proxy<Remote> {
    keys::api::Proxy(Remote::new(keys::SERVICE))
}
fn profiles() -> profiles_client_api::api::Proxy<Remote> {
    profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE))
}
/// Asks an open page to say "read my files again" to those of `to` who are there now.
fn tell(to: Vec<String>) {
    use psibase_client_plugin::message::Messages;
    if let (false, Ok(bytes)) = (
        to.is_empty(),
        teams_client_api::TeamsWire::Wrote(teams_client_api::Wrote { v: 1 }).pack(),
    ) {
        emit().tell(to, bytes);
    }
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

/// Only this app's own views, with somebody signed in. The answer: who.
fn me() -> Result<String> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the app's own page"));
    }
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    fill(&mut out)?;
    Ok(out)
}
#[cfg(target_os = "wasi")]
fn fill(bytes: &mut [u8]) -> Result<()> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the device gave no randomness"));
    }
    Ok(())
}
#[cfg(not(target_os = "wasi"))]
fn fill(bytes: &mut [u8]) -> Result<()> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(bytes))
        .map_err(|_| Error::new("no randomness"))
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn new_id() -> Result<String> {
    Ok(hex(&random::<16>()?))
}
fn is_id(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn is_account(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 24
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}
fn is_channel_name(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= api::MAX_CHANNEL_NAME
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

// ---- sealing with a secret the members share ----
//
// The shared crate's box is ONE BOX A SECRET (its nonce comes from the
// secret). A file is stored again and again under one team secret, so each
// storing gets a secret of its own: SHA-256 of a domain, the shared secret
// and 32 fresh random bytes, which are kept in front of the box.
const FILE_KEY_DOMAIN: &[u8] = b"psibase teams/1/file-key";

fn one_time(secret: &[u8; 32], salt: &[u8; 32]) -> [u8; 32] {
    let mut input = Vec::with_capacity(FILE_KEY_DOMAIN.len() + 64);
    input.extend_from_slice(FILE_KEY_DOMAIN);
    input.extend_from_slice(secret);
    input.extend_from_slice(salt);
    psibase_app_keys::sha256(&input)
}
pub fn seal_with(
    secret: &[u8; 32],
    salt: &[u8; 32],
    context: &str,
    plain: &[u8],
) -> Result<Vec<u8>> {
    let sealed = psibase_app_keys::box_seal(&one_time(secret, salt), context.as_bytes(), plain)
        .map_err(|_| Error::new("that could not be sealed"))?;
    let mut out = salt.to_vec();
    out.extend_from_slice(&sealed);
    Ok(out)
}
/// None: not sealed with this secret for this context, or changed.
pub fn open_with(secret: &[u8; 32], context: &str, sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < 32 {
        return None;
    }
    let salt: [u8; 32] = sealed[..32].try_into().ok()?;
    psibase_app_keys::box_open(&one_time(secret, &salt), context.as_bytes(), &sealed[32..]).ok()
}
// (A part is sealed for its place AND its number: a full part stored again under another number does not open.)
fn file_context(team: &str, account: &str, part: usize) -> String {
    format!("teams/1/file/{team}/{account}/{part}")
}
fn direct_context(team: &str, from: &str, to: &str, part: usize) -> String {
    format!("teams/1/direct/{team}/{from}/{to}/{part}")
}
fn picture_context(team: &str, account: &str, file: &str) -> String {
    format!("teams/1/picture/{team}/{account}/{file}")
}
fn secret_of(joined: &Joined) -> Result<[u8; 32]> {
    joined.secret[..]
        .try_into()
        .map_err(|_| Error::new("this team's record on your device is damaged"))
}

// ---- the person's own record ----

async fn own() -> Result<Own> {
    loop {
        if let Some(own) = STATE.with(|s| s.borrow().own.clone()) {
            return Ok(own);
        }
        // (Read by one task however many ask: each reading is an opening by the vault.)
        let read = std::cell::Cell::new(None);
        once(Reading::Own, || async {
            read.set(Some(read_own().await?));
            Ok(true)
        })
        .await?;
        if let Some(own) = read.take() {
            return Ok(own);
        }
        // (Another task read it. It is held now, unless another account was signed in meanwhile: then
        // it is read for that one.)
    }
}

/// The person's own record as it is stored now, and it is held from here on.
async fn read_own() -> Result<Own> {
    let of = held_of();
    let own = match files().app_read(OWN_FILE.to_string()).await? {
        None => Own::default(),
        Some(bytes) => {
            let unreadable = || Error::new("your list of teams could not be read");
            let boxed = psio::from_pssz::<Boxed>(&bytes).map_err(|_| unreadable())?;
            let plain = unbox(&boxed, OWN_CONTEXT).await?.ok_or_else(unreadable)?;
            psio::from_pssz::<Own>(&plain).map_err(|_| unreadable())?
        }
    };
    keep_own(&of, own.clone());
    // (The person's teams are known now: where they could not be read when the account was signed in, what
    // waits in them is looked for now.)
    badge::look();
    Ok(own)
}

/// The person's own record, held for the account `of` and for no other.
fn keep_own(of: &str, own: Own) {
    let another = STATE.with(|s| {
        let mut state = s.borrow_mut();
        if state.of != of {
            return false;
        }
        let another = state.own.as_ref() != Some(&own);
        state.own = Some(own);
        another
    });
    if another {
        // (The person's teams, or what they saved.)
        live::say();
    }
}

/// Room in the person's files for this app: asked once, in Files' own page.
async fn room() -> Result<()> {
    if files().app_usage(files::tier::FILES).await?.granted {
        return Ok(());
    }
    files()
        .app_request(files::tier::FILES, QUOTA)
        .await
        .map(|_| ())
}

async fn own_store(own: Own) -> Result<()> {
    let of = held_of();
    room().await?;
    let boxed = box_for_me(OWN_CONTEXT, &psio::to_pssz(&own)).await?;
    files()
        .app_write(OWN_FILE.to_string(), psio::to_pssz(&boxed))
        .await?;
    keep_own(&of, own);
    Ok(())
}

async fn joined(team: &str) -> Result<Joined> {
    own()
        .await?
        .teams
        .into_iter()
        .find(|t| t.id == team)
        .ok_or_else(|| Error::new(NOT_IN_TEAM))
}

// ---- reading a team ----

/// What a part of `account`'s file of the team says, from its stored
/// bytes, and whether it is full. None: it does not open under the team's
/// secret for its place, or is not in a form this version reads.
fn open_part(
    team: &Joined,
    account: &str,
    n: usize,
    stored: &[u8],
) -> Result<Option<(Stored, bool)>> {
    let plain = open_with(
        &secret_of(team)?,
        &file_context(&team.id, account, n),
        stored,
    );
    Ok(plain.and_then(|plain| {
        psio::from_pssz::<Stored>(&plain).ok().map(|stored| {
            let full = plain.len() >= parts::FULL || stored.v == fold::CLOSED;
            (stored, full)
        })
    }))
}

/// The parts of `account`'s file of the team, where they are kept: the
/// files `t/<team>/<n>` in the account's own files. What is fetched from
/// there or stored there is kept on this device too, as it is stored.
struct TeamFile<'a> {
    team: &'a Joined,
    account: &'a str,
    /// The parts the folder has NOW, each with its id, where the folder
    /// was listed: then an id costs no request, and a part that is not
    /// listed is not asked for. None: not listed (a writer looks at the
    /// one part it adds to, whose id is asked for by itself).
    listed: Option<&'a BTreeMap<usize, Id>>,
    /// The store on this device, where it is open.
    device: Option<&'a Secret>,
    /// A PART THAT WAS FETCHED WAS NOT WHAT THE LIST SAID OF IT (it has
    /// another id, or is not there): its owner stored between the list
    /// and the read. What was read is then not what the list's id names,
    /// and the folder's id is not known of it ([`read_file`]).
    another: Cell<bool>,
}
impl TeamFile<'_> {
    fn path(&self, n: usize) -> String {
        format!("t/{}/{n}", self.team.id)
    }
    /// The file as the device keeps it (`account`: its owner's number).
    fn kept(&self, account: u64) -> kept::Of<'_> {
        kept::Of::Member {
            team: &self.team.id,
            account,
        }
    }
    /// Keeps the stored bytes of part `n` on the device.
    async fn keep(&self, n: usize, stored: &[u8]) {
        if let (Some(device), Some(number)) = (self.device, fold::number(self.account)) {
            kept::put_part(device, self.kept(number), n, stored).await;
        }
    }
    /// Says on the device which parts are kept and what the folder's id
    /// was when they were read (none: NOT KNOWN). After the parts it
    /// speaks of.
    async fn keep_file(&self, folder: Option<&Id>, parts: &[Part<Stored, Id>]) {
        if let (Some(device), Some(number)) = (self.device, fold::number(self.account)) {
            let ids = parts.iter().map(|part| part.id);
            kept::put_file(device, self.kept(number), folder, ids).await;
        }
    }
}
impl parts::Store for TeamFile<'_> {
    type What = Stored;
    type Id = Id;
    async fn id(&self, n: usize) -> Result<Option<Id>> {
        match self.listed {
            Some(listed) => Ok(listed.get(&n).copied()),
            None => {
                files()
                    .app_id_of(self.account.to_string(), self.path(n))
                    .await
            }
        }
    }
    async fn get(&self, n: usize) -> Result<Option<(Stored, Id, bool)>> {
        // (A part the folder's list does not have is not there: nothing is asked.)
        if self.listed.is_some_and(|listed| !listed.contains_key(&n)) {
            return Ok(None);
        }
        let stored = if self.account == host::user() {
            files().app_read(self.path(n)).await?
        } else {
            files()
                .app_read_of(self.account.to_string(), self.path(n))
                .await?
        };
        let Some(stored) = stored else {
            // (Listed, and there no more.)
            self.another.set(self.listed.is_some());
            return Ok(None);
        };
        let id = files::id_of(&stored);
        if self
            .listed
            .is_some_and(|listed| listed.get(&n) != Some(&id))
        {
            self.another.set(true);
        }
        // A part that does not open under the team's secret is not a member's word: the file ends before it.
        let Some((what, full)) = open_part(self.team, self.account, n, &stored)? else {
            return Ok(None);
        };
        self.keep(n, &stored).await;
        Ok(Some((what, id, full)))
    }
    async fn put(&self, n: usize, what: &Stored) -> Result<(Id, bool)> {
        let plain = psio::to_pssz(what);
        let sealed = seal_with(
            &secret_of(self.team)?,
            &random()?,
            &file_context(&self.team.id, self.account, n),
            &plain,
        )?;
        files().app_write(self.path(n), sealed.clone()).await?;
        self.keep(n, &sealed).await;
        Ok((
            files::id_of(&sealed),
            plain.len() >= parts::FULL || what.v == fold::CLOSED,
        ))
    }
}

/// What is held of `account`'s file of the team, with the id its folder
/// had when that was read (none: not known): what the plugin holds in
/// memory, or else, at a start, what the device kept of it when its store
/// was opened (the device is not asked here: [`store`]). A kept part that
/// does not open ends it there.
fn held_file(team: &Joined, account: &str) -> (Vec<Part<Stored, Id>>, Option<Id>) {
    let held = with_held(&team.id, |held| {
        held.parts
            .get(account)
            .map(|parts| (parts.clone(), held.folders.get(account).copied()))
    });
    if let Some(held) = held {
        return held;
    }
    let Some(number) = fold::number(account) else {
        return (Vec::new(), None);
    };
    let of = kept::Of::Member {
        team: &team.id,
        account: number,
    };
    let kept = STATE.with(|s| kept::file(&s.borrow().kept, of));
    let mut parts = Vec::new();
    for (n, (id, stored)) in kept.parts.into_iter().enumerate() {
        match open_part(team, account, n, &stored) {
            Ok(Some((what, full))) => parts.push(Part { what, id, full }),
            _ => return (parts, None),
        }
    }
    (parts, kept.folder)
}

/// The pictures a member's parts name.
fn pictures_in(parts: &[Part<Stored, Id>]) -> BTreeSet<String> {
    parts
        .iter()
        .flat_map(|part| &part.what.entries)
        .flat_map(|entry| &entry.pictures)
        .map(|picture| picture.file.clone())
        .collect()
}

/// The number a part's file is named by. None: the name is no part's.
fn part_number(name: &str) -> Option<usize> {
    name.parse::<usize>().ok().filter(|n| n.to_string() == name)
}

/// THE ID EACH OF THESE ACCOUNTS' FOLDER OF THE TEAM HAS NOW (`t/<team>`;
/// none: the account has no such folder), in ONE request for all of them,
/// which reads nothing (`app_ids_of`). Where that one request fails (Files
/// refuses a call whole for one place it cannot take, and who a team's
/// members are is its members' word), each is asked for by itself, so
/// that one account's failure is that account's alone.
async fn folders_now(team: &Joined, accounts: &[String]) -> Vec<Result<Option<Id>>> {
    let path = format!("t/{}", team.id);
    let places = accounts
        .iter()
        .map(|account| files::Place {
            account: account.clone(),
            path: path.clone(),
        })
        .collect();
    ids_now(places).await
}

/// THE ID EACH OF THESE PLACES HAS NOW (none: there is no such file or
/// folder), in ONE request for all of them, which reads nothing
/// (`app_ids_of`; a request for every `MAX_PLACES` of them). Where a
/// request fails, each of its places is asked for by itself, so that one
/// place's failure is that place's alone.
async fn ids_now(places: Vec<files::Place>) -> Vec<Result<Option<Id>>> {
    let mut now = Vec::with_capacity(places.len());
    for some in places.chunks(files::MAX_PLACES) {
        match files().app_ids_of(some.to_vec()).await {
            Ok(ids) if ids.len() == some.len() => now.extend(ids.into_iter().map(Ok)),
            _ => {
                for place in some {
                    let id = files()
                        .app_id_of(place.account.clone(), place.path.clone())
                        .await;
                    now.push(id);
                }
            }
        }
    }
    now
}

/// The folder `path` of `account`'s files as it is stored now: ITS OWN ID
/// WITH THE PARTS IT HAS, each with its id (its files that are named as a
/// part is), FROM ONE READ OF THE FOLDER (Files' `app_folder`,
/// `app_folder_of`: one request, which reads no part). The parts are
/// those of exactly the folder that has this id, so what is read by this
/// list is held under THIS id and never under one that was asked for
/// apart from it: the folder's owner may store between two questions.
/// None: there is no such folder.
///
/// A folder Files could not read as one (it changed while Files read it:
/// Files refuses, and answers nothing mixed) is a folder that could not
/// be read, as any failure here is: nothing asks again by itself.
async fn listing(account: &str, path: String) -> Result<Option<(Id, BTreeMap<usize, Id>)>> {
    let folder = if account == host::user() {
        files().app_folder(path).await?
    } else {
        files().app_folder_of(account.to_string(), path).await?
    };
    Ok(folder.map(|folder| {
        let parts = folder
            .entries
            .into_iter()
            .filter(|entry| entry.kind == "file")
            .filter_map(|entry| Some((part_number(&entry.name)?, entry.id)))
            .collect();
        (folder.id, parts)
    }))
}

/// What is held of a file of parts, made what its folder lists now
/// (`store` knows the list). THE FILE IS EVERY PART THE LIST HAS, in the
/// order of their numbers from 0 on, and A PART THAT IS NOT FULL DOES NOT
/// END IT: one can lie before the last (two devices of the person stored
/// one part at the same moment, and the one that had not filled it came
/// second; or the network undid a storing that filled a part after the
/// next was begun), and what its owner wrote after it is theirs all the
/// same.
///
///   - a held part is kept while its id is the listed one, and fetched
///     again where it is another (its owner added to it, or stored it
///     again with less in it: `free_space`);
///   - a listed part that is not held is fetched;
///   - THE FIRST NUMBER THE LIST LACKS ENDS THE FILE, as a part does that
///     is there no more or does not open. So a list with a part 1 and no
///     part 0 is a file of NO parts: what part 1 holds is shown again
///     once its owner has stored a part 0 (their next line begins one).
///
/// (A storing has no list: it asks about the last part it holds and reads
/// by number from there, `parts::read`, and so sees a part another device
/// began at its next look, as it sees that device's lines.)
async fn read_listed<S: parts::Store<Id = Id>>(
    store: &S,
    mut held: Vec<Part<S::What, Id>>,
    listed: &BTreeMap<usize, Id>,
) -> Result<Vec<Part<S::What, Id>>> {
    let mut n = 0;
    while n < parts::MOST {
        // (A part that is held under the id the list gives is not read again.)
        let as_listed = held
            .get(n)
            .is_some_and(|part| listed.get(&n) == Some(&part.id));
        if !as_listed {
            // (A part the list lacks is not there, and nothing is asked for it: the store's `get`.)
            let Some((what, id, full)) = parts::Store::get(store, n).await? else {
                break;
            };
            let part = Part { what, id, full };
            match held.get_mut(n) {
                Some(place) => *place = part,
                None => held.push(part),
            }
        }
        n += 1;
    }
    held.truncate(n);
    Ok(held)
}

/// The parts a folder lists now, each with its id (none: there is no such
/// folder), FOR A FREEING (`free_space`). A freeing looks at every part
/// of a file and may store any of them again, so it reads the file as a
/// look does, by this list ([`read_listed`]): a part is then never stored
/// from what is held where another device of the person's added to it
/// since. A message's storing need not: it stores the last part alone,
/// which `parts::read` asks about.
async fn listed_parts(account: &str, path: String) -> Result<BTreeMap<usize, Id>> {
    Ok(listing(account, path)
        .await?
        .map(|(_, listed)| listed)
        .unwrap_or_default())
}

/// `account`'s file of the team as it is now, with its folder's id:
/// `held` is what is held of it ([`held_file`]), and `now` the id its
/// folder has (just asked for; none: the account has no such folder).
///
/// ONE ID SAYS THAT NOTHING UNDER THE FOLDER CHANGED: where it is the id
/// the folder had when what is held was read, nothing of the folder is
/// listed or read. Where it is another, the folder is listed, which gives
/// each part's id, and a part is fetched only where what is held of it is
/// not what is listed ([`read_listed`]).
///
/// THE ID THE FILE IS HELD UNDER IS THE ONE THAT CAME WITH THE LIST
/// ([`listing`]), not `now`: `now` was asked for before the list, and says
/// only that something changed. And it is held under that id only where
/// every part that was fetched IS the one the list names: where one is
/// another (its owner stored between the list and the read) the folder's
/// id is NOT KNOWN of what is held, and the next look lists it again.
/// Else a storing that is undone afterwards would leave what was undone
/// held under the id the folder has again.
///
/// What a part that was fetched again does not name any more of its
/// owner's pictures is kept on this device no longer.
async fn read_file(
    team: &Joined,
    account: &str,
    (held, folder): (Vec<Part<Stored, Id>>, Option<Id>),
    now: Option<Id>,
    device: Option<&Secret>,
) -> Result<(Vec<Part<Stored, Id>>, Option<Id>)> {
    let Some(now) = now else {
        return Ok((Vec::new(), None));
    };
    if folder == Some(now) {
        return Ok((held, folder));
    }
    let (id, listed) = match listing(account, format!("t/{}", team.id)).await? {
        Some((id, listed)) => (Some(id), listed),
        // (The folder is there no more: it has no parts, and no id.)
        None => (None, BTreeMap::new()),
    };
    let store = TeamFile {
        team,
        account,
        listed: Some(&listed),
        device,
        another: Cell::new(false),
    };
    let before = pictures_in(&held);
    let parts = read_listed(&store, held, &listed).await?;
    if let (Some(device), Some(number)) = (device, fold::number(account)) {
        let after = pictures_in(&parts);
        for picture in before.difference(&after) {
            kept::erase_picture(device, &team.id, number, picture).await;
        }
    }
    let folder = id.filter(|_| !store.another.get());
    // (After the parts it speaks of, each by its id: a part the device did not take is another than the one
    // named here, and the folder's id is then not believed of it.)
    store.keep_file(folder.as_ref(), &parts).await;
    Ok((parts, folder))
}
fn whole(parts: &[Part<Stored, Id>]) -> Stored {
    fold::whole(parts.iter().map(|part| &part.what))
}

/// Reads every member's file of the team: what changed of it since it was
/// held or kept ([`read_file`]). Members a file names are read too, until
/// no file names anybody new. The answer: whether what is held changed.
///
/// AT MOST ONE READ OF A TEAM IS UNDER WAY: whoever asks meanwhile waits
/// for it and has its answer ([`once`]).
async fn read_team(team: &Joined) -> Result<bool> {
    once(Reading::Team(team.id.clone()), || read_team_now(team)).await
}

/// Reads the team ([`read_team_once`]), AND AGAIN WHERE THE PERSON'S OWN
/// FILE OF IT WAS STORED WHILE IT WAS READ (they wrote in a channel): what
/// the read was told of that file is older than what is held then, and to
/// apply it would take the person's line away until something made the
/// plugin look. It is read again because something changed, never because
/// time passed, and from its question on. After [`READS`] times it fails,
/// as a team that could not be read: the next look reads it. (As a
/// conversation is: [`read_conversation_direct_now`].)
async fn read_team_now(team: &Joined) -> Result<bool> {
    let user = host::user();
    for again in 0..READS {
        // (Another account signed in meanwhile: nothing is read on for this one.)
        if again > 0 && held_of() != user {
            return Ok(false);
        }
        if let Some(changed) = read_team_once(team, &user).await? {
            return Ok(changed);
        }
    }
    Err(Error::new("it changed while it was read: look again"))
}

/// One read of every member's file of the team. The answer: whether what
/// is held changed; NONE: the person's own file was stored while this
/// read, and nothing of the read was applied.
async fn read_team_once(team: &Joined, user: &str) -> Result<Option<bool>> {
    let user = user.to_string();
    let device = store().await;
    // (How often the person's own file was stored, as this read begins: `Held::own_changes`.)
    let began = with_held(&team.id, |held| held.own_changes);
    let mut known: BTreeSet<String> = team.members.iter().cloned().collect();
    known.insert(user.clone());
    // WHAT IS HELD of each member's file, or kept on the device: it names the members there were when it was
    // read, so that ONE request asks about every one of them.
    let mut held: BTreeMap<String, (Vec<Part<Stored, Id>>, Option<Id>)> = BTreeMap::new();
    loop {
        let next: Vec<String> = known
            .iter()
            .filter(|a| !held.contains_key(*a))
            .take(api::MAX_MEMBERS.saturating_sub(held.len()))
            .cloned()
            .collect();
        if next.is_empty() {
            break;
        }
        for account in next {
            let file = held_file(team, &account);
            known.extend(
                file.0
                    .iter()
                    .flat_map(|part| &part.what.members)
                    .filter(|m| is_account(m))
                    .cloned(),
            );
            held.insert(account, file);
        }
    }
    let mut read: BTreeMap<String, Vec<Part<Stored, Id>>> = BTreeMap::new();
    let mut folders: BTreeMap<String, Id> = BTreeMap::new();
    let mut failed = Vec::new();
    loop {
        let next: Vec<String> = known
            .iter()
            .filter(|a| !read.contains_key(*a) && !failed.contains(*a))
            .take(api::MAX_MEMBERS)
            .cloned()
            .collect();
        if next.is_empty() || read.len() >= api::MAX_MEMBERS {
            break;
        }
        // (One request says of every one of them whether anything changed.)
        let now = folders_now(team, &next).await;
        for (account, now) in next.into_iter().zip(now) {
            let file = match now {
                Ok(now) => {
                    let held = match held.remove(&account) {
                        Some(held) => held,
                        None => held_file(team, &account),
                    };
                    read_file(team, &account, held, now, device.as_ref()).await
                }
                Err(why) => Err(why),
            };
            match file {
                Ok((file, folder)) => {
                    known.extend(
                        file.iter()
                            .flat_map(|part| &part.what.members)
                            .filter(|m| is_account(m))
                            .cloned(),
                    );
                    if let Some(folder) = folder {
                        folders.insert(account.clone(), folder);
                    }
                    read.insert(account, file);
                }
                Err(_) => failed.push(account),
            }
        }
    }
    // A MEMBER WHO COULD NOT BE ASKED ABOUT, OR READ, KEEPS WHAT IS HELD OF THEM: what was read before, or AT A
    // START WHAT THE DEVICE KEPT OF THEM when its store was opened (`held_file`), with the id their folder
    // had then. It is shown as what is held, never as what Files said: they are named in `unread_from` until
    // a look reads them, and that look compares what is held with what their folder has then. (One of whom
    // nothing is held is held with nothing: a folder with nothing in it, found later, is then no change.)
    let behind: Vec<(String, (Vec<Part<Stored, Id>>, Option<Id>))> = failed
        .iter()
        .map(|account| (account.clone(), held_file(team, account)))
        .collect();
    let mut again = false;
    let changed = held_mut(&user, &team.id, |held| {
        // THE PERSON'S OWN FILE WAS STORED WHILE THIS READ: its answer is not applied (it holds of that file
        // what was held before the storing).
        if held.own_changes != began {
            again = true;
            return None;
        }
        for (account, (before, folder)) in behind {
            read.insert(account.clone(), before);
            if let Some(folder) = folder {
                folders.insert(account, folder);
            }
        }
        let changed = held.parts != read || !held.read;
        // (Whether who is named is another: an open query says who is.)
        let noticed = held.unread_from != failed;
        held.files = read
            .iter()
            .map(|(account, parts)| (account.clone(), whole(parts)))
            .collect();
        held.parts = read;
        held.folders = folders;
        held.unread_from = failed;
        held.read = true;
        Some((
            changed,
            noticed,
            held.parts
                .keys()
                .filter_map(|a| fold::number(a))
                .collect::<Vec<u64>>(),
        ))
    })
    .flatten();
    if again {
        return Ok(None);
    }
    // (What is held as it was read is found in memory from here on: what the device kept of it when the store
    // was opened is held no longer.)
    if let Some((_, _, read)) = &changed {
        STATE.with(|s| {
            let mut state = s.borrow_mut();
            for account in read {
                let of = kept::Of::Member {
                    team: &team.id,
                    account: *account,
                };
                kept::held(&mut state.kept, of);
            }
        });
    }
    let (changed, noticed) =
        changed.map_or((false, false), |(changed, noticed, _)| (changed, noticed));
    if changed || noticed {
        live::say();
    }
    // (What a teammate wrote may wait for the person.)
    badge::look();
    Ok(Some(changed))
}

async fn ensure_read(team: &Joined) -> Result<()> {
    if !STATE.with(|s| s.borrow().held.get(&team.id).is_some_and(|h| h.read)) {
        read_team(team).await?;
    }
    Ok(())
}

fn with_held<T>(team: &str, f: impl FnOnce(&Held) -> T) -> T {
    STATE.with(|s| f(s.borrow().held.get(team).unwrap_or(&Held::default())))
}

/// The ids of a team's channels, from what is held of it.
fn channels_of(team: &str) -> Vec<String> {
    with_held(team, |held| {
        let files: Vec<(&str, &Stored)> = held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
        fold::channels(&files)
            .into_iter()
            .map(|channel| channel.id)
            .collect()
    })
}

/// The direct conversations of a team that are held, as a view names them
/// (`@account`). Each is held as its two files, under (whose, to whom): the
/// teammate is the one of the two who is not the person (`me`: their
/// account number).
fn direct_of(me: u64, team: &str) -> Vec<String> {
    with_held(team, |held| {
        let peers: BTreeSet<&String> = held
            .direct
            .keys()
            .map(|(from, to)| match fold::number(from) == Some(me) {
                true => to,
                false => from,
            })
            .collect();
        peers.into_iter().map(|peer| format!("@{peer}")).collect()
    })
}

fn members_of(team: &Joined) -> Vec<String> {
    with_held(&team.id, |held| {
        let files: Vec<(&str, &Stored)> = held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
        let mut known = team.members.clone();
        known.push(host::user());
        fold::members(&known, &files)
    })
}

/// WHICH TEAMMATE A TEXT IS, BY THE ACCOUNT'S NUMBER: the member, under
/// the name files are kept under, whose number the text's is. An account's
/// name and the text of its number are ONE teammate, and a text that is no
/// member's is nobody. (Who is a member is known from the team's files:
/// they are held before this is asked.) ONE FUNCTION FOR THE CALLS AND THE
/// QUERIES: a page that was shown a conversation under either text reads
/// it, marks it read and writes in it under that text.
fn teammate(team: &Joined, text: &str) -> Option<String> {
    let number = fold::number(text)?;
    members_of(team)
        .into_iter()
        .find(|member| is_account(member) && fold::number(member) == Some(number))
}

/// The conversation a call names AS IT IS HELD: a channel's id as it is,
/// and the one with a teammate as `@` and the account as files are kept
/// under it ([`teammate`]; the team is read first where it was not).
/// Everything a call does from there on, it does under that text. A text
/// that is no member's fails the call here, before anything is read or
/// stored under it.
async fn held_as(team: &Joined, conversation: &str) -> Result<String> {
    let Some(text) = conversation.strip_prefix('@') else {
        return Ok(conversation.to_string());
    };
    ensure_read(team).await?;
    match teammate(team, text) {
        Some(peer) => Ok(format!("@{peer}")),
        None => Err(Error::new(NOT_A_TEAMMATE)),
    }
}

/// THE PERSON STORED PARTS OF THEIR OWN FILE OF THE TEAM: what was stored
/// is held from here on.
///
/// THE FOLDER'S ID IS NOT KNOWN FROM HERE ON: a storing answers none, and
/// whatever id is held of the folder is older than the storing (the one
/// it had when it was last read, or the one a look that ended WHILE the
/// parts were being stored held it under). It is dropped, so that what is
/// held is never taken for what is stored because the folder has an old
/// id again (a storing that the network undid). The device needs no word
/// of it: its file's row names each kept part by its id, and a part that
/// was stored here is another (`kept`).
///
/// AND THE STORING COUNTS ([`Held`]): a read of the team that was under
/// way was told what the file held BEFORE it, and does not put that back
/// ([`read_team_now`]). It counts here, where it ends: until then what is
/// held is what was held before, and a read may apply that.
fn stored_own(user: &str, team: &str, mine: Vec<Part<Stored, Id>>) {
    held_mut(user, team, |held| {
        held.files.insert(user.to_string(), whole(&mine));
        held.parts.insert(user.to_string(), mine);
        held.folders.remove(user);
        held.own_changes += 1;
    });
}

/// A STORING KEEPS THE LINES THIS INSTANCE STORED ITSELF AND THE PART NOW
/// LACKS. A storing reads the part it adds to as Files has it, and stores
/// the whole part in its place. Where the network undid an earlier storing
/// of this instance (its block was dropped, and the queue has not applied
/// it again yet, or gave it up), the part that is fetched is the part from
/// before that storing: to add to it as it is would store the new line
/// WITHOUT the earlier one, which was answered as stored.
///
/// So what this instance stored into the part it last wrote of a file is
/// remembered ([`Held`]), and a storing into that part puts back those of
/// them the part lacks. NOT what is past its conversation's limit: a line
/// the part lacks and that is past it was taken out (another device of
/// the person's freed the space) and stays out. NOT A CHANGE OF THE LIMIT
/// either. Put back, it would count from the day it was made: where the
/// network undid it and a look has since shown the conversation without
/// it, what was written under the limit that is shown would be past the
/// old one at once, for everybody, and gone from its writers' files at
/// their next storing. A message that is put back is only there again;
/// the limit is the person's to set again. What this instance frees
/// itself it remembers no longer ([`forget`]): it does not put that
/// back, whatever it hears of the limit afterwards. When the next part
/// begins, what was remembered of the part before is let go.
///
/// WHAT THIS DOES NOT DO. It brings back nothing another device stored.
/// Where another device freed a line under a limit this instance has not
/// read yet, or under one that this instance then hears was made longer
/// before, the line is not past the limit as this instance knows it and
/// is put back once (a picture it had is gone); where it is past the
/// limit for the others, every reader leaves it out and the next storing
/// or freeing that knows the limit takes it out. And what is remembered
/// ends with the instance: a line stored before the plugin was started
/// again, or into a part before the last, is not put back.
///
/// `wrote`: what was remembered of this part (none: nothing, or of
/// another part). `past`: whether an entry is past its limit.
fn put_back(entries: &mut Vec<Entry>, wrote: Option<&[Entry]>, past: impl Fn(&Entry) -> bool) {
    for entry in wrote.unwrap_or_default() {
        let lacked = !entries.iter().any(|held| held.id == entry.id);
        if lacked && entry.kind != fold::KEEP && !past(entry) {
            entries.push(entry.clone());
        }
    }
}

/// The number of the part a storing adds to (`parts::write`): the last
/// where it is not full, else a new one.
fn written_part<T>(parts: &[Part<T, Id>]) -> usize {
    parts.len() - usize::from(parts.last().is_some_and(|last| !last.full))
}

/// What this instance stored itself into part `n` of `user`'s file (`of`:
/// none, their own file of the team; else their file for that teammate),
/// where that is the part it last wrote. OF WHAT IS HELD FOR `user`, as
/// [`remember`] and [`forget`] are: a storing that was under way when
/// another account signed in to the instance is given nothing of what
/// that account stored.
fn wrote(user: &str, team: &str, of: Option<&str>, n: usize) -> Option<Vec<Entry>> {
    held_mut(user, team, |held| {
        held.wrote
            .get(&of.map(str::to_string))
            .filter(|(part, _)| *part == n)
            .map(|(_, entries)| entries.clone())
    })
    .flatten()
}

/// The entries of a part as it is stored that are this instance's own:
/// those that were remembered of it (`wrote`) and those added now (the
/// part did not have them: `had`).
fn own_of(entries: &[Entry], wrote: Option<&[Entry]>, had: &BTreeSet<String>) -> Vec<Entry> {
    let wrote = wrote.unwrap_or_default();
    entries
        .iter()
        .filter(|entry| !had.contains(&entry.id) || wrote.iter().any(|own| own.id == entry.id))
        .cloned()
        .collect()
}

/// Part `n` of that file was stored, with these entries of this
/// instance's own in it: they are what is remembered of the file now.
fn remember(user: &str, team: &str, of: Option<&str>, n: usize, own: Vec<Entry>) {
    held_mut(user, team, |held| {
        held.wrote.insert(of.map(str::to_string), (n, own));
    });
}

/// This instance freed these entries of that file itself: they are
/// remembered no longer.
fn forget(user: &str, team: &str, of: Option<&str>, gone: &[Entry]) {
    held_mut(user, team, |held| {
        if let Some((_, own)) = held.wrote.get_mut(&of.map(str::to_string)) {
            own.retain(|entry| !gone.iter().any(|freed| freed.id == entry.id));
        }
    });
}

/// Adds to the person's own file of the team and stores the part it went
/// in (`f` is given that part: the last one, or a new one). Read again
/// first, so that what another device of theirs stored is not written over;
/// in the file's turn, so that what another storing of this instance adds
/// is not ([`turn`]); and with what this instance stored into that part
/// and the part lacks put back ([`put_back`]).
async fn change(team: &Joined, f: impl FnOnce(&mut Stored) -> Result<()>) -> Result<()> {
    let user = host::user();
    room().await?;
    let device = store().await;
    let _turn = turn(&user, format!("t/{}", team.id)).await;
    let store = TeamFile {
        team,
        account: &user,
        listed: None,
        device: device.as_ref(),
        another: Cell::new(false),
    };
    // (Of what is held only the one part that is added to is looked at: its id is asked for, and it is fetched
    // only where that is another.)
    let (held, _) = held_file(team, &user);
    let mine = parts::read(&store, &held).await?;
    let before = mine.len();
    let lines = lines_of(team);
    let n = written_part(&mine);
    let wrote = wrote(&user, &team.id, None, n);
    let mut own = Vec::new();
    let mine = parts::write(&store, mine, Stored::default(), |part| {
        // (What this instance stored into this part and the part lacks: `put_back`.)
        put_back(&mut part.entries, wrote.as_deref(), |e| is_past(&lines, e));
        // What is past its channel's limit is left out of the part that is stored anyway: no transaction of
        // its own. (A message with pictures waits for the person's press, `free_space`, which takes the
        // pictures out too.)
        part.entries
            .retain(|e| !(e.pictures.is_empty() && is_past(&lines, e)));
        let had: BTreeSet<String> = part.entries.iter().map(|e| e.id.clone()).collect();
        f(part)?;
        own = own_of(&part.entries, wrote.as_deref(), &had);
        part.v = 1;
        Ok(())
    })
    .await?;
    remember(&user, &team.id, None, n, own);
    // ANOTHER PART BEGAN: the device is told that it is one of the kept ones, and that the folder's id is not
    // known (the id the folder had before is never said of a part that was stored since).
    if mine.len() != before {
        store.keep_file(None, &mine).await;
    }
    stored_own(&user, &team.id, mine);
    live::say();
    emit().changed(team.id.clone());
    tell(
        members_of(team)
            .into_iter()
            .filter(|m| *m != user)
            .collect(),
    );
    Ok(())
}

// ---- direct conversations ----

/// Opens a box for the signed-in person: the vault gives the box's secret.
async fn unbox(boxed: &Boxed, context: &[u8]) -> Result<Option<Vec<u8>>> {
    let Ok((eph, rest)) = psibase_app_keys::split_sealed(&boxed.sealed) else {
        return Ok(None);
    };
    let key = match boxed.kind {
        keys::key_kind::FIRST_CONTACT => host::AppKey::first_contact(),
        keys::key_kind::PLAIN => host::AppKey::plain("enc"),
        _ => return Ok(None),
    };
    let secrets = host::app_decap(
        key,
        boxed.key.clone(),
        vec![host::DecapItem {
            eph: eph.to_vec(),
            context: context.to_vec(),
        }],
    )
    .await?;
    Ok(secrets
        .first()
        .and_then(|secret| keys::open_box(secret, context, rest)))
}

/// A box that only `account`'s vault opens, for its key in this app.
async fn box_for(account: &str, context: &[u8], plain: &[u8]) -> Result<Boxed> {
    let app = host::service();
    let key = directory().key_of(account.to_string(), app).await?;
    let chain = keys::chain_id(&host::chain())
        .ok_or_else(|| Error::new("the network did not say which it is"))?;
    let sealed = key.seal(&chain, context, plain, &random()?).map_err(|_| match key.state {
        keys::key_state::NO_ACCOUNT => Error::new(format!("there is no account named {account}")),
        keys::key_state::CHANGED => Error::new(format!("{account}'s key changed: look at it in your account's panel before writing to them")),
        _ => Error::new(format!("{account} has not signed in with a passkey yet, so nothing can be locked for them")),
    })?;
    Ok(Boxed {
        kind: key.kind,
        key: key.key,
        sealed,
    })
}

/// A box that only the signed-in person's own vault opens: sealed to their key in this app, which the vault
/// makes from their passkey (so it opens on every device of theirs).
async fn box_for_me(context: &[u8], plain: &[u8]) -> Result<Boxed> {
    let key = host::app_pub("enc").await?;
    let point: [u8; 33] = key[..]
        .try_into()
        .map_err(|_| Error::new("your vault gave no key for this app"))?;
    let scope = psibase_app_keys::Scope {
        chain_id: keys::chain_id(&host::chain())
            .ok_or_else(|| Error::new("the network did not say which it is"))?,
        account: keys::number_of(&host::user()).ok_or_else(|| Error::new("sign in first"))?,
        app: keys::number_of(&host::service()).ok_or_else(|| Error::new("this app has no name"))?,
    };
    let sealed = psibase_app_keys::seal_to(&point, &scope, context, plain, &random()?)
        .map_err(|_| Error::new("that could not be sealed"))?;
    Ok(Boxed {
        kind: keys::key_kind::PLAIN,
        key,
        sealed,
    })
}

/// The parts of the file `from` keeps for `to`, where they are kept: the
/// files `d/<team>/<to>/<n>` in `from`'s own files. The signed-in person
/// is one of the two. What is fetched from there or stored there is kept
/// on this device too, as it is stored.
struct DirectFileOf<'a> {
    team: &'a Joined,
    from: &'a str,
    to: &'a str,
    /// The parts the folder has NOW, each with its id, where the folder
    /// was listed (as [`TeamFile`]'s). None: not listed (a writer looks
    /// at the one part it adds to, whose id is asked for by itself).
    listed: Option<&'a BTreeMap<usize, Id>>,
    /// The store on this device, where it is open.
    device: Option<&'a Secret>,
    /// THE FILE'S SECRET, once the vault opened a part's box, with that
    /// box: every part of a file carries the one secret in the same two
    /// boxes, so the vault is asked ONCE for a file and not once for each
    /// of its parts. (A part with another box is opened by itself.)
    secret: RefCell<Option<(Boxed, [u8; 32])>>,
    /// A part that was fetched was not what the list said of it (as
    /// [`TeamFile`]'s).
    another: Cell<bool>,
}
impl<'a> DirectFileOf<'a> {
    fn new(
        team: &'a Joined,
        from: &'a str,
        to: &'a str,
        listed: Option<&'a BTreeMap<usize, Id>>,
        device: Option<&'a Secret>,
    ) -> Self {
        DirectFileOf {
            team,
            from,
            to,
            listed,
            device,
            secret: RefCell::new(None),
            another: Cell::new(false),
        }
    }
    fn path(&self, n: usize) -> String {
        format!("d/{}/{}/{n}", self.team.id, self.to)
    }
    /// The box of a part that the signed-in person's vault opens.
    fn mine<'b>(&self, for_peer: &'b Boxed, for_me: &'b Boxed) -> &'b Boxed {
        match self.from == host::user() {
            true => for_me,
            false => for_peer,
        }
    }
    /// A part of the file is held, opened: its secret is the file's.
    fn knows(&self, part: Option<&Part<DirectPart, Id>>) {
        if let Some(part) = part {
            let boxed = self.mine(&part.what.for_peer, &part.what.for_me).clone();
            *self.secret.borrow_mut() = Some((boxed, part.what.secret));
        }
    }
    /// The file as the device keeps it. None: one of the two has no account's name.
    fn kept(&self) -> Option<kept::Of<'_>> {
        Some(kept::Of::Direct {
            team: &self.team.id,
            from: fold::number(self.from)?,
            to: fold::number(self.to)?,
        })
    }
    /// Keeps the stored bytes of part `n` on the device.
    async fn keep(&self, n: usize, stored: &[u8]) {
        if let (Some(device), Some(of)) = (self.device, self.kept()) {
            kept::put_part(device, of, n, stored).await;
        }
    }
    /// Says on the device which parts are kept and what the folder's id
    /// was when they were read (none: NOT KNOWN). After the parts it
    /// speaks of.
    async fn keep_file(&self, folder: Option<&Id>, parts: &[Part<DirectPart, Id>]) {
        if let (Some(device), Some(of)) = (self.device, self.kept()) {
            let ids = parts.iter().map(|part| part.id);
            kept::put_file(device, of, folder, ids).await;
        }
    }
    /// What part `n` says, from its stored bytes, and whether it is full.
    ///
    /// A part that is there and does not open is said, never passed over:
    /// the person would otherwise see a conversation with lines missing
    /// and no word of it.
    async fn open(&self, n: usize, bytes: &[u8]) -> Result<(DirectPart, bool)> {
        let (team, from, to) = (self.team, self.from, self.to);
        let whose = if from == host::user() {
            format!("your messages to {to}")
        } else {
            format!("{from}'s messages to you")
        };
        let unreadable = |why: &str| Error::new(format!("{whose} could not be opened ({why})"));
        let file = psio::from_pssz::<DirectFile>(bytes)
            .map_err(|_| unreadable("the file is not in a form this version reads"))?;
        let boxed = self.mine(&file.for_peer, &file.for_me);
        let known = self
            .secret
            .borrow()
            .as_ref()
            .filter(|(of, _)| of == boxed)
            .map(|(_, secret)| *secret);
        let secret = match known {
            Some(secret) => secret,
            None => {
                let secret = unbox(boxed, DIRECT_CONTEXT)
                    .await?
                    .and_then(|s| <[u8; 32]>::try_from(&s[..]).ok())
                    .ok_or_else(|| unreadable("your key does not open it"))?;
                *self.secret.borrow_mut() = Some((boxed.clone(), secret));
                secret
            }
        };
        let plain = open_with(&secret, &direct_context(&team.id, from, to, n), &file.body);
        let (stored, size) = plain
            .and_then(|p| Some((psio::from_pssz::<StoredDirect>(&p).ok()?, p.len())))
            .ok_or_else(|| unreadable("it was changed after it was locked"))?;
        Ok((
            DirectPart {
                for_peer: file.for_peer,
                for_me: file.for_me,
                secret,
                v: stored.v,
                entries: stored.entries,
            },
            size >= parts::FULL || stored.v == fold::CLOSED,
        ))
    }
}
impl parts::Store for DirectFileOf<'_> {
    type What = DirectPart;
    type Id = Id;
    async fn id(&self, n: usize) -> Result<Option<Id>> {
        match self.listed {
            Some(listed) => Ok(listed.get(&n).copied()),
            None => files().app_id_of(self.from.to_string(), self.path(n)).await,
        }
    }
    async fn get(&self, n: usize) -> Result<Option<(DirectPart, Id, bool)>> {
        // (A part the folder's list does not have is not there: nothing is asked.)
        if self.listed.is_some_and(|listed| !listed.contains_key(&n)) {
            return Ok(None);
        }
        let bytes = if self.from == host::user() {
            files().app_read(self.path(n)).await?
        } else {
            files()
                .app_read_of(self.from.to_string(), self.path(n))
                .await?
        };
        let Some(bytes) = bytes else {
            // (Listed, and there no more.)
            self.another.set(self.listed.is_some());
            return Ok(None);
        };
        let id = files::id_of(&bytes);
        if self
            .listed
            .is_some_and(|listed| listed.get(&n) != Some(&id))
        {
            self.another.set(true);
        }
        let (what, full) = self.open(n, &bytes).await?;
        self.keep(n, &bytes).await;
        Ok(Some((what, id, full)))
    }
    async fn put(&self, n: usize, what: &DirectPart) -> Result<(Id, bool)> {
        let plain = psio::to_pssz(&StoredDirect {
            v: what.v,
            entries: what.entries.clone(),
        });
        let body = seal_with(
            &what.secret,
            &random()?,
            &direct_context(&self.team.id, self.from, self.to, n),
            &plain,
        )?;
        let file = psio::to_pssz(&DirectFile {
            v: 1,
            for_peer: what.for_peer.clone(),
            for_me: what.for_me.clone(),
            body,
        });
        let id = files::id_of(&file);
        files().app_write(self.path(n), file.clone()).await?;
        self.keep(n, &file).await;
        Ok((id, plain.len() >= parts::FULL || what.v == fold::CLOSED))
    }
}

/// What is held of the file `from` keeps for `to`, with the id its folder
/// had when that was read (none: not known): what the plugin holds in
/// memory, or else, at a start, what the device kept of it when its store
/// was opened (the device is not asked here: [`store`]), opened now: the
/// vault is asked once for the file. A kept part that does not open ends
/// it there.
///
/// A FOLDER THAT WAS LISTED AND HAD NO FIRST PART IS HELD AS THAT: no part
/// of the file is held then, and the id the folder was listed under is
/// ([`read_conversation_once`]). The answer is no parts UNDER THAT ID, so
/// the folder is not listed again while it has it: without the id every
/// look would list it, until the person's next line to the teammate.
async fn held_direct(
    team: &Joined,
    from: &str,
    to: &str,
) -> (Vec<Part<DirectPart, Id>>, Option<Id>) {
    let pair = (from.to_string(), to.to_string());
    let held = with_held(&team.id, |held| {
        let folder = held.direct_folders.get(&pair).copied();
        match held.direct_parts.get(&pair) {
            Some(parts) => Some((parts.clone(), folder)),
            // (No part is held, and its folder had none to begin a file with under this id.)
            None => folder.map(|folder| (Vec::new(), Some(folder))),
        }
    });
    if let Some(held) = held {
        return held;
    }
    let file = DirectFileOf::new(team, from, to, None, None);
    let Some(of) = file.kept() else {
        return (Vec::new(), None);
    };
    let kept = STATE.with(|s| kept::file(&s.borrow().kept, of));
    let mut parts = Vec::new();
    for (n, (id, stored)) in kept.parts.into_iter().enumerate() {
        match file.open(n, &stored).await {
            Ok((what, full)) => parts.push(Part { what, id, full }),
            Err(_) => return (parts, None),
        }
    }
    (parts, kept.folder)
}

/// The file `from` keeps for `to` as it is now, with its folder's id, and
/// whether its folder was listed for it: `held` is what is held of it
/// ([`held_direct`]), and `now` the id its folder has (just asked for;
/// none: there is no such folder, nothing was written). READ AS A MEMBER'S
/// FILE OF THE TEAM IS ([`read_file`]): where the folder has the id it had
/// when what is held was read, nothing of it is listed or read; where it
/// is another, the folder is listed and a part is fetched only where what
/// is held of it is not what is listed ([`read_listed`]); the id it is
/// held under is the one that came with the list, and none where a part
/// that was fetched is not the one the list names. The file's row on the
/// device is its caller's to write, once the answer is applied.
async fn read_direct_file(
    team: &Joined,
    (from, to): (&str, &str),
    (held, folder): (Vec<Part<DirectPart, Id>>, Option<Id>),
    now: Option<Id>,
    device: Option<&Secret>,
) -> Result<(Vec<Part<DirectPart, Id>>, Option<Id>, bool)> {
    let Some(now) = now else {
        return Ok((Vec::new(), None, false));
    };
    if folder == Some(now) {
        return Ok((held, folder, false));
    }
    let (id, listed) = match listing(from, format!("d/{}/{to}", team.id)).await? {
        Some((id, listed)) => (Some(id), listed),
        // (The folder is there no more: it has no parts, and no id.)
        None => (None, BTreeMap::new()),
    };
    let store = DirectFileOf::new(team, from, to, Some(&listed), device);
    store.knows(held.first());
    let parts = read_listed(&store, held, &listed).await?;
    Ok((parts, id.filter(|_| !store.another.get()), true))
}
fn said(parts: &[Part<DirectPart, Id>]) -> Vec<Entry> {
    parts
        .iter()
        .flat_map(|part| part.what.entries.iter().cloned())
        .collect()
}

/// How often what is held of the person's conversation with `peer` was changed ([`Held`]).
fn direct_changes(team: &str, peer: &str) -> u64 {
    with_held(team, |held| {
        held.direct_changes.get(peer).copied().unwrap_or(0)
    })
}

/// THE PERSON STORED PARTS OF WHAT THEY WROTE TO `peer`: what was stored
/// is held from here on. The id of that file's folder is not known from
/// here on, and the storing counts, where it ENDS: as of the person's own
/// file of the team ([`stored_own`]). A read of the conversation that was
/// under way was told what the file held before the storing, and does not
/// put that back; one that ended while the parts were being stored holds
/// the folder under the id it had before, which is dropped here.
fn stored_direct(user: &str, team: &str, peer: &str, mine: Vec<Part<DirectPart, Id>>) {
    let pair = (user.to_string(), peer.to_string());
    held_mut(user, team, |held| {
        held.direct.insert(pair.clone(), said(&mine));
        held.direct_parts.insert(pair.clone(), mine);
        held.direct_folders.remove(&pair);
        *held.direct_changes.entry(peer.to_string()).or_default() += 1;
    });
}

/// Reads both files of the conversation with `peer`. The answer: whether what is held of it changed.
/// (At most one read of a conversation is under way, as of a team: [`once`].)
async fn read_conversation_direct(team: &Joined, peer: &str) -> Result<bool> {
    read_conversation_with(team, peer, None).await
}

/// The same, where the ids its two folders have now were just asked for
/// with other conversations' ([`read_conversations`]): the person's
/// folder for the teammate, then the teammate's for the person; and how
/// often what is held of the conversation had been changed when they
/// were asked for.
async fn read_conversation_with(
    team: &Joined,
    peer: &str,
    now: Option<([Result<Option<Id>>; 2], u64)>,
) -> Result<bool> {
    once(Reading::Direct(team.id.clone(), peer.to_string()), || {
        read_conversation_direct_now(team, peer, now)
    })
    .await
}

/// The two folders of the person's conversation with `peer`: where the
/// person's file for the teammate is, then the teammate's for the person.
fn direct_places(team: &Joined, user: &str, peer: &str) -> [files::Place; 2] {
    [
        files::Place {
            account: user.to_string(),
            path: format!("d/{}/{peer}", team.id),
        },
        files::Place {
            account: peer.to_string(),
            path: format!("d/{}/{user}", team.id),
        },
    ]
}

/// How often a conversation, or a team, is read in one go: once, and again
/// each time what is held of it was changed while it was read.
const READS: usize = 4;

/// Reads the conversation ([`read_conversation_once`]), AND AGAIN WHERE
/// WHAT IS HELD OF IT WAS CHANGED WHILE IT WAS READ (the person wrote to
/// the teammate): what the read was told is older than what is held then,
/// and to leave it at that would show the person's line without what the
/// teammate wrote before it until something made the plugin look. It is
/// read again because something changed, never because time passed, and
/// from its question on. After [`READS`] times it fails, as a conversation
/// that could not be read: the next look reads it.
async fn read_conversation_direct_now(
    team: &Joined,
    peer: &str,
    now: Option<([Result<Option<Id>>; 2], u64)>,
) -> Result<bool> {
    let user = host::user();
    let mut now = now;
    for again in 0..READS {
        // (Another account signed in meanwhile: nothing is read on for this one.)
        if again > 0 && held_of() != user {
            return Ok(false);
        }
        if let Some(changed) = read_conversation_once(team, &user, peer, now.take()).await? {
            return Ok(changed);
        }
    }
    Err(Error::new("it changed while it was read: look again"))
}

/// ONE QUESTION SAYS OF BOTH FILES WHETHER ANYTHING CHANGED: the ids of
/// the two folders (asked for here unless `now` has them). Each file is
/// then read as its folder's id says ([`read_direct_file`]). The answer:
/// whether what is held of the conversation changed; NONE: what is held
/// was changed while this read, and nothing of the read was applied.
async fn read_conversation_once(
    team: &Joined,
    user: &str,
    peer: &str,
    now: Option<([Result<Option<Id>>; 2], u64)>,
) -> Result<Option<bool>> {
    let user = user.to_string();
    let device = store().await;
    // WHAT IS HELD OF THE CONVERSATION MAY BE CHANGED WHILE IT IS READ: the person writes to the teammate, or
    // another read of it ends first. So an answer is applied only where what is held is what it was WHEN THE
    // QUESTION WAS ASKED (`began`: `direct_changes` then). Ids that were asked for with other conversations'
    // BEFORE what is held of this one was changed are not used: the question is asked again, for this one.
    let now = now.filter(|(_, began)| *began == direct_changes(&team.id, peer));
    let ([mine_now, theirs_now], began) = match now {
        Some(now) => now,
        None => {
            let began = direct_changes(&team.id, peer);
            let mut now = ids_now(direct_places(team, &user, peer).to_vec())
                .await
                .into_iter();
            (
                [
                    now.next().unwrap_or(Ok(None)),
                    now.next().unwrap_or(Ok(None)),
                ],
                began,
            )
        }
    };
    let (my_file, their_file) = (
        (user.clone(), peer.to_string()),
        (peer.to_string(), user.clone()),
    );
    let mine_held = held_direct(team, &user, peer).await;
    let theirs_held = held_direct(team, peer, &user).await;
    // A CONVERSATION THAT CANNOT BE ASKED ABOUT (the question failed for one of its two folders) KEEPS WHAT IS
    // HELD OF IT, or at a start what the device kept of it, and its teammate is named in the team's notice
    // (`behind`) until it can be: what is shown of it may be behind, and it is shown as that, never as what
    // Files said. Where nothing is held or kept of it, the failure is the read's.
    let known = !mine_held.0.is_empty()
        || !theirs_held.0.is_empty()
        || with_held(&team.id, |held| held.direct_parts.contains_key(&their_file));
    let mut behind = false;
    // (The person's folder for the teammate is there no more: Files said so.)
    let mine_gone = matches!(mine_now, Ok(None));
    let (mine, my_folder, my_listed) = match mine_now {
        Ok(now) => read_direct_file(team, (&user, peer), mine_held, now, device.as_ref()).await?,
        Err(why) if !known => return Err(why),
        Err(_) => {
            behind = true;
            (mine_held.0, mine_held.1, false)
        }
    };
    let (theirs, their_folder, their_listed) = match theirs_now {
        Ok(now) => read_direct_file(team, (peer, &user), theirs_held, now, device.as_ref()).await?,
        Err(why) if !known => return Err(why),
        Err(_) => {
            behind = true;
            (theirs_held.0, theirs_held.1, false)
        }
    };
    // THE FILES' ROWS ON THE DEVICE, of each file whose folder was listed: after the parts they speak of, each
    // part by its id (as of a member's file of the team).
    for (listed, (from, to), parts, folder) in [
        (my_listed, (user.as_str(), peer), &mine, &my_folder),
        (their_listed, (peer, user.as_str()), &theirs, &their_folder),
    ] {
        if listed {
            let file = DirectFileOf::new(team, from, to, None, device.as_ref());
            file.keep_file(folder.as_ref(), parts).await;
        }
    }
    let mut again = false;
    let changed = held_mut(&user, &team.id, |held| {
        // WHAT IS HELD WAS CHANGED WHILE THIS READ: its answer is not applied (it is read again). (The device
        // was told the files' rows all the same. Each is true by itself: the id that came with its list, and
        // each part by its content's id.)
        if held.direct_changes.get(peer).copied().unwrap_or(0) != began {
            again = true;
            return None;
        }
        let mut changed = false;
        if !mine.is_empty() {
            let entries = said(&mine);
            changed |= held.direct.insert(my_file.clone(), entries.clone()) != Some(entries);
            held.direct_parts.insert(my_file.clone(), mine);
        } else if mine_gone || my_listed {
            // (The folder is there no more, or it was listed and has no first part: nothing of the
            // person's file is held any longer, and what was is shown no more. Their next line begins
            // a first part, and what the folder has after it is the file's again: `read_listed`. The
            // id it was listed under is held below, and says that until the folder has another:
            // `held_direct`.)
            let before = held.direct.remove(&my_file);
            held.direct_parts.remove(&my_file);
            changed |= before.is_some_and(|before| !before.is_empty());
        }
        // (Held even when they have written nothing yet: it is how the conversation is known to be open.)
        let entries = said(&theirs);
        let before = held.direct.insert(their_file.clone(), entries.clone());
        changed |= before.as_ref().is_some_and(|before| *before != entries);
        held.direct_parts.insert(their_file.clone(), theirs);
        // (The id each folder had when its file was read: none where it is not known.)
        for (file, folder) in [(&my_file, my_folder), (&their_file, their_folder)] {
            match folder {
                Some(folder) => held.direct_folders.insert(file.clone(), folder),
                None => held.direct_folders.remove(file),
            };
        }
        // (Whether the teammate is named in the team's notice is another now.)
        let noticed = match (fold::number(peer), behind) {
            (Some(number), true) => held.behind.insert(number, peer.to_string()).is_none(),
            (Some(number), false) => held.behind.remove(&number).is_some(),
            (None, _) => false,
        };
        *held.direct_changes.entry(peer.to_string()).or_default() += 1;
        // (Whether it changed, and whether it is another for an open query: the first time it is held too.)
        Some((changed, changed || before.is_none() || noticed))
    })
    .flatten();
    if again {
        return Ok(None);
    }
    // (What is held as it was read is found in memory from here on: what the device kept of the two files
    // when the store was opened is held no longer.)
    if let (Some(_), Some(me), Some(them)) = (&changed, fold::number(&user), fold::number(peer)) {
        STATE.with(|s| {
            let mut state = s.borrow_mut();
            for (from, to) in [(me, them), (them, me)] {
                let of = kept::Of::Direct {
                    team: &team.id,
                    from,
                    to,
                };
                kept::held(&mut state.kept, of);
            }
        });
    }
    let (changed, another) = changed.unwrap_or((false, false));
    if another {
        live::say();
    }
    // (What the teammate wrote may wait for the person.)
    badge::look();
    Ok(Some(changed))
}

/// Reads the person's conversation with each of these teammates. ONE
/// QUESTION asks for the ids of all their folders, two a conversation
/// ([`ids_now`]), and each conversation is then read as its two say
/// ([`read_conversation_with`]). The answers, one a teammate: whether
/// what is held of the conversation changed.
async fn read_conversations(team: &Joined, peers: &[String]) -> Vec<Result<bool>> {
    let user = host::user();
    // (What is held of each, as it is when the question is asked.)
    let began: Vec<u64> = peers
        .iter()
        .map(|peer| direct_changes(&team.id, peer))
        .collect();
    let places = peers
        .iter()
        .flat_map(|peer| direct_places(team, &user, peer))
        .collect();
    let mut now = ids_now(places).await.into_iter();
    let mut read = Vec::with_capacity(peers.len());
    for (peer, began) in peers.iter().zip(began) {
        let two = [
            now.next().unwrap_or(Ok(None)),
            now.next().unwrap_or(Ok(None)),
        ];
        read.push(read_conversation_with(team, peer, Some((two, began))).await);
    }
    read
}

/// The teammates whose direct conversation with the person can be read:
/// every other member under a name a file is kept under.
fn teammates(team: &Joined) -> Vec<String> {
    let me = rt::user_number().value;
    members_of(team)
        .into_iter()
        .filter(|peer| is_account(peer) && fold::number(peer) != Some(me))
        .collect()
}

/// Reads the direct conversations of the team that are not held yet: what
/// each teammate wrote to the person, and the person to them. One that
/// cannot be read now stays unread: nothing is known of it, and why is
/// kept for a live query that asks for that conversation itself.
async fn read_directs(team: &Joined) {
    let of = held_of();
    let opened = opened_direct(team);
    let peers: Vec<String> = teammates(team)
        .into_iter()
        .filter(|peer| !opened.contains(peer))
        .collect();
    // (One question for all of them: `read_conversations`.)
    for (peer, read) in peers.iter().zip(read_conversations(team, &peers).await) {
        if let Err(why) = read {
            failed(
                &of,
                query::Lack::Direct(team.id.clone(), peer.clone()),
                &why,
            );
        }
    }
}

/// Whether a teammate's direct conversation is neither held nor known to
/// be unreadable now: a live query that counts what is unread has
/// [`read_directs`] read first.
fn directs_lack(team: &Joined) -> bool {
    let opened = opened_direct(team);
    teammates(team).into_iter().any(|peer| {
        !opened.contains(&peer) && failure_of(&query::Lack::Direct(team.id.clone(), peer)).is_none()
    })
}

/// Reads every member's file of the team again, and every direct conversation of it (each is two files of
/// its own): those that are held, and a teammate's who was not one when they were read. How far each
/// conversation was read is asked of the device again too: another page of the person's on this device may
/// have read further. The answer: whether anything held of the team's files changed.
///
/// AT MOST ONE SUCH READ OF A TEAM IS UNDER WAY: whoever asks meanwhile
/// (`refresh` pressed twice, a note heard while it runs) waits for it and
/// has its answer ([`once`]).
async fn read_again(team: &Joined) -> Result<bool> {
    once(Reading::Again(team.id.clone()), || read_again_now(team)).await
}

async fn read_again_now(team: &Joined) -> Result<bool> {
    held_mut(&host::user(), &team.id, |held| held.marks.clear());
    // (An open query that says what is unread asks the device again.)
    live::say();
    let mut changed = read_team(team).await?;
    // The conversations that are held, then each teammate's that is not: ONE question for the folders of
    // all of them (`read_conversations`). One that is held and cannot be read fails the look, as before;
    // one that was not held stays unread, and why is kept (`read_directs`).
    let of = held_of();
    let opened = opened_direct(team);
    let mut peers: Vec<String> = opened.iter().cloned().collect();
    peers.extend(
        teammates(team)
            .into_iter()
            .filter(|peer| !opened.contains(peer)),
    );
    let mut failure = None;
    for (peer, read) in peers.iter().zip(read_conversations(team, &peers).await) {
        match (read, opened.contains(peer)) {
            (Ok(another), true) => changed |= another,
            (Ok(_), false) => {}
            (Err(why), true) => failure = failure.or(Some(why)),
            (Err(why), false) => failed(
                &of,
                query::Lack::Direct(team.id.clone(), peer.clone()),
                &why,
            ),
        }
    }
    match failure {
        Some(why) => Err(why),
        None => Ok(changed),
    }
}

/// The teammates whose direct conversation this page has opened.
fn opened_direct(team: &Joined) -> BTreeSet<String> {
    let user = host::user();
    with_held(&team.id, |held| {
        held.direct
            .keys()
            .map(|(from, to)| {
                if *from == user {
                    to.clone()
                } else {
                    from.clone()
                }
            })
            .collect()
    })
}

async fn change_direct(
    team: &Joined,
    peer: &str,
    f: impl FnOnce(&mut Vec<Entry>) -> Result<()>,
) -> Result<()> {
    let user = host::user();
    room().await?;
    let device = store().await;
    // (In the file's turn, as the person's own file of the team: `change`.)
    let _turn = turn(&user, format!("d/{}/{peer}", team.id)).await;
    let file = DirectFileOf::new(team, &user, peer, None, device.as_ref());
    // (Of what is held only the one part that is added to is looked at: its id is asked for, and it is fetched
    // only where that is another.)
    let (held, _) = held_direct(team, &user, peer).await;
    file.knows(held.first());
    let mine = parts::read(&file, &held).await?;
    let before = mine.len();
    // A new part carries the file's one secret in the same two boxes; the first part makes them.
    let fresh = match mine.last() {
        Some(last) => DirectPart {
            entries: Vec::new(),
            v: 1,
            ..last.what.clone()
        },
        None => {
            let secret: [u8; 32] = random()?;
            DirectPart {
                for_peer: box_for(peer, DIRECT_CONTEXT, &secret).await?,
                for_me: box_for_me(DIRECT_CONTEXT, &secret).await?,
                secret,
                v: 1,
                entries: Vec::new(),
            }
        }
    };
    let line = with_held(&team.id, |held| line_of(held, &user, &format!("@{peer}")));
    let n = written_part(&mine);
    let wrote = wrote(&user, &team.id, Some(peer), n);
    let mut own = Vec::new();
    let mine = parts::write(&file, mine, fresh, |part| {
        // (What this instance stored into this part and the part lacks: `put_back`.)
        put_back(&mut part.entries, wrote.as_deref(), |e| fold::past(e, line));
        part.entries
            .retain(|e| !(e.pictures.is_empty() && fold::past(e, line)));
        let had: BTreeSet<String> = part.entries.iter().map(|e| e.id.clone()).collect();
        f(&mut part.entries)?;
        own = own_of(&part.entries, wrote.as_deref(), &had);
        Ok(())
    })
    .await?;
    remember(&user, &team.id, Some(peer), n, own);
    // ANOTHER PART BEGAN: the device is told that it is one of the kept ones, and that the folder's id is not
    // known.
    if mine.len() != before {
        file.keep_file(None, &mine).await;
    }
    // (The folder's id is not known from here on, and the storing counts: as of the person's own file of the
    // team, `change`.)
    stored_direct(&user, &team.id, peer, mine);
    live::say();
    emit().changed(team.id.clone());
    tell(vec![peer.to_string()]);
    Ok(())
}

// ---- how long a conversation keeps its messages (the rules: `fold`) ----

/// Who may change a conversation's limit, and the changes they made, from what is held of the team. A channel's:
/// whoever made it and whoever made the team (its first channel). A direct conversation's: the two.
fn limit_of(held: &Held, user: &str, conversation: &str) -> (Vec<String>, Vec<fold::Kept>) {
    if let Some(peer) = conversation.strip_prefix('@') {
        let none = Vec::new();
        let mine = held
            .direct
            .get(&(user.to_string(), peer.to_string()))
            .unwrap_or(&none);
        let theirs = held
            .direct
            .get(&(peer.to_string(), user.to_string()))
            .unwrap_or(&none);
        return (
            vec![user.to_string(), peer.to_string()],
            fold::kept(
                &[(user, mine.as_slice()), (peer, theirs.as_slice())],
                "",
                &|_| true,
            ),
        );
    }
    let stored: Vec<(&str, &Stored)> = held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
    let makers = fold::makers(&stored);
    let mut managers: Vec<String> = [conversation, GENERAL]
        .iter()
        .filter_map(|c| makers.get(*c).cloned())
        .collect();
    managers.dedup();
    let files: Vec<(&str, &[Entry])> = held
        .files
        .iter()
        .map(|(a, f)| (a.as_str(), f.entries.as_slice()))
        .collect();
    let changes = fold::kept(&files, conversation, &|who| {
        managers.iter().any(|m| m == who)
    });
    (managers, changes)
}

/// The time below which nothing of the conversation is shown or kept, now.
fn line_of(held: &Held, user: &str, conversation: &str) -> u64 {
    fold::cutoff(
        &limit_of(held, user, conversation).1,
        psibase_client_plugin::rt::now_ms(),
    )
}

/// That line for each of the team's channels that has one.
fn lines_of(team: &Joined) -> BTreeMap<String, u64> {
    let user = host::user();
    with_held(&team.id, |held| {
        let stored: Vec<(&str, &Stored)> =
            held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
        fold::channels(&stored)
            .into_iter()
            .map(|c| (line_of(held, &user, &c.id), c.id))
            .filter(|(line, _)| *line > 0)
            .map(|(line, id)| (id, line))
            .collect()
    })
}

/// Whether an entry of the person's own team file is past its channel's line.
fn is_past(lines: &BTreeMap<String, u64>, entry: &Entry) -> bool {
    lines
        .get(&entry.conv)
        .is_some_and(|line| fold::past(entry, *line))
}

fn kilobytes(bytes: usize) -> String {
    match bytes {
        0..1024 => format!("{bytes} bytes"),
        _ => format!("{} KB", bytes.div_ceil(1024)),
    }
}

// ---- a conversation, folded ----

/// A conversation's lines, read where they are not held. (`conversation`
/// as it is held: [`held_as`].)
async fn folded(team: &Joined, conversation: &str) -> Result<Vec<Line>> {
    let own = own().await?;
    let saved: BTreeSet<String> = own.saved.into_iter().collect();
    let user = host::user();
    if let Some(peer) = conversation.strip_prefix('@') {
        // Read when it is first opened; after that when the page looks again (`refresh`) or its writer says so (`heard`).
        if !opened_direct(team).contains(peer) {
            read_conversation_direct(team, peer).await?;
        }
    } else {
        ensure_read(team).await?;
    }
    Ok(folded_held(&user, &team.id, conversation, &saved))
}

/// A conversation's lines FROM WHAT IS HELD of the team for `user`: nothing is read.
fn folded_held(user: &str, team: &str, conversation: &str, saved: &BTreeSet<String>) -> Vec<Line> {
    with_held(team, |held| {
        let (_, changes) = limit_of(held, user, conversation);
        let line = fold::cutoff(&changes, psibase_client_plugin::rt::now_ms());
        if let Some(peer) = conversation.strip_prefix('@') {
            let none = Vec::new();
            let mine = held
                .direct
                .get(&(user.to_string(), peer.to_string()))
                .unwrap_or(&none);
            let theirs = held
                .direct
                .get(&(peer.to_string(), user.to_string()))
                .unwrap_or(&none);
            // (An entry of a direct file names no conversation: the two files ARE it, and each of the two
            // calls it by the other's name.)
            return fold::fold(
                &[(user, mine.as_slice()), (peer, theirs.as_slice())],
                "",
                saved,
                &changes,
                line,
            );
        }
        let files: Vec<(&str, &[Entry])> = held
            .files
            .iter()
            .map(|(a, f)| (a.as_str(), f.entries.as_slice()))
            .collect();
        fold::fold(&files, conversation, saved, &changes, line)
    })
}

// ---- how far a conversation was read (on the device: `kept::Marks`) ----

/// The conversation as its reading is kept: a channel by its id, the one
/// with a teammate alone by the teammate's NUMBER. None: `@` what is no
/// account.
fn kept_conversation(conversation: &str) -> Option<kept::Conversation<'_>> {
    match conversation.strip_prefix('@') {
        Some(peer) => fold::number(peer).map(kept::Conversation::With),
        None => Some(kept::Conversation::Channel(conversation)),
    }
}

/// THE DEVICE'S STORE FOR WHAT ONLY THE DEVICE KNOWS: how far the account
/// `of` has read. Where it is not open (the vault or the device does not
/// answer), or another account is signed in by now (the store is that
/// account's), that is a FAILURE and never a guess: neither "nothing was
/// read" nor "everything was".
async fn store_of(of: &str) -> Result<Secret> {
    match store().await {
        Some(store) if held_of() == of => Ok(store),
        _ => Err(Error::new("what this device keeps could not be opened")),
    }
}

/// How far the account `of` has read the conversation: from what is held,
/// and asked of the device the first time.
async fn marks_of(of: &str, team: &str, conversation: &str) -> Result<fold::Marks> {
    if let Some(marks) = with_held(team, |held| held.marks.get(conversation).cloned()) {
        return Ok(marks);
    }
    // (Nobody's conversation: nothing is kept of it, and the device is not asked.)
    let Some(which) = fold::number(of).and(kept_conversation(conversation)) else {
        return Ok(fold::Marks::new());
    };
    let store = store_of(of).await?;
    let (marks, _) = kept::marks(&store, team, which).await?;
    held_mut(of, team, |held| {
        held.marks.insert(conversation.to_string(), marks.clone())
    });
    Ok(marks)
}

/// Adds `marks` to what the device holds of the conversation for the
/// account `of`, and never takes anything from it: another page of the
/// person's on this device may have read further meanwhile, so what is
/// stored is read first and the row is written only if it is still that
/// (`kept::put_marks`). The answer: what the device holds now.
async fn keep_marks(
    of: &str,
    team: &str,
    conversation: &str,
    marks: &fold::Marks,
) -> Result<fold::Marks> {
    if fold::number(of).is_none() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    let Some(which) = kept_conversation(conversation) else {
        return Err(Error::new("there is no such conversation"));
    };
    let now = loop {
        let store = store_of(of).await?;
        let (before, seen) = kept::marks(&store, team, which).await?;
        // (ANOTHER ACCOUNT WAS SIGNED IN while the device was asked: the device's tables are that
        // account's from here on, and nothing of this one's is written into them.)
        if held_of() != of {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
        }
        let now = fold::both(&before, marks);
        // (What the device holds says it already: nothing is written.)
        if now == before || kept::put_marks(&store, team, which, &now, &seen).await? {
            break now;
        }
    };
    held_mut(of, team, |held| {
        held.marks.insert(conversation.to_string(), now.clone())
    });
    Ok(now)
}

/// The messages of a conversation the account `of` has not viewed, oldest
/// first, FROM WHAT IS HELD of the team (nothing of a teammate's is read).
async fn unread_of(of: &str, team: &str, conversation: &str) -> Result<Vec<Line>> {
    let Some(me) = fold::number(of) else {
        return Ok(Vec::new());
    };
    let all = folded_held(of, team, conversation, &BTreeSet::new());
    // (Where nobody else wrote, nothing is unread, and the device is not asked.)
    if fold::unread(&all, me, &fold::Marks::new()).is_empty() {
        return Ok(Vec::new());
    }
    let marks = marks_of(of, team, conversation).await?;
    Ok(fold::unread(&all, me, &marks)
        .into_iter()
        .cloned()
        .collect())
}

/// (`conversation` as it is held: [`held_as`].)
async fn add_entry(team: &Joined, conversation: &str, entry: Entry) -> Result<()> {
    match conversation.strip_prefix('@') {
        Some(peer) => {
            let mut entry = entry;
            entry.conv.clear();
            change_direct(team, peer, |entries| Ok(entries.push(entry))).await
        }
        None => {
            let known = with_held(&team.id, |held| {
                let files: Vec<(&str, &Stored)> =
                    held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
                fold::channels(&files).iter().any(|c| c.id == conversation)
            });
            if !known {
                return Err(Error::new("there is no such channel"));
            }
            change(team, |mine| Ok(mine.entries.push(entry))).await
        }
    }
}

/// The names that are HELD of these accounts: an account whose name was not read is shown by its account.
/// Nothing is asked of anybody here, so a list is never kept waiting for a name.
fn held_names(accounts: &[String]) -> BTreeMap<String, String> {
    STATE.with(|s| {
        accounts
            .iter()
            .map(|a| {
                (
                    a.clone(),
                    s.borrow()
                        .names
                        .get(a)
                        .cloned()
                        .unwrap_or_else(|| a.clone()),
                )
            })
            .collect()
    })
}

/// Reads from Profiles the names of those of `accounts` that are not held yet. The answer: whether a name that
/// is shown changed. Whether this app may read profiles is the person's to say, in Profiles' own question:
/// this call waits for their answer, which is why no list waits for this call. Where they said no it fails, and
/// teammates stay shown by their accounts.
async fn read_names(accounts: &[String]) -> Result<bool> {
    let lacking: Vec<String> = STATE.with(|s| {
        accounts
            .iter()
            .filter(|a| !s.borrow().names.contains_key(*a))
            .cloned()
            .collect()
    });
    if lacking.is_empty() {
        return Ok(false);
    }
    let found = profiles()
        .profiles(
            lacking
                .iter()
                .take(profiles_client_api::MAX_PROFILES)
                .cloned()
                .collect(),
        )
        .await?;
    let changed = STATE.with(|s| {
        let mut state = s.borrow_mut();
        let mut changed = false;
        for profile in found {
            let name = if profile.display_name.is_empty() {
                profile.account.clone()
            } else {
                profile.display_name
            };
            changed |= name != profile.account;
            state.names.insert(profile.account, name);
        }
        changed
    });
    if changed {
        live::say();
        // (A notice names who wrote.)
        badge::look();
    }
    Ok(changed)
}

// ---- what the calls and the live query's fields answer, FROM WHAT IS HELD ----
//
// One definition for both: a call reads what it needs and answers by these;
// a field of the live query (`query`) is answered by them once what it
// needs is held. Nothing here reads.

/// Who is signed in, with the name that is held.
fn session_held(account: &str) -> Session {
    Session {
        account: account.to_string(),
        name: held_names(&[account.to_string()])
            .remove(account)
            .unwrap_or_else(|| account.to_string()),
    }
}

/// The lines the person saved, as a set.
fn saved_ids(own: &Own) -> BTreeSet<String> {
    own.saved.iter().cloned().collect()
}

/// A team as its files say it.
fn team_held(user: &str, joined: &Joined) -> Team {
    let members = members_of(joined);
    let named = held_names(&members);
    let (channels, unread_from): (Vec<Channel>, Vec<String>) = with_held(&joined.id, |held| {
        let files: Vec<(&str, &Stored)> = held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
        // (Whoever's file of the team could not be read and whoever's conversation with the person could
        // not be asked about: each account once, by its number.)
        let named: BTreeSet<u64> = held
            .unread_from
            .iter()
            .filter_map(|account| fold::number(account))
            .collect();
        let mut unread_from = held.unread_from.clone();
        unread_from.extend(
            held.behind
                .iter()
                .filter(|(number, _)| !named.contains(number))
                .map(|(_, peer)| peer.clone()),
        );
        // (ONE LIST, in the order of the numbers: whose file failed is not put before whose
        // conversation did.)
        unread_from.sort_by_key(|account| fold::number(account));
        (fold::channels(&files), unread_from)
    });
    // Whoever the person has a direct file for, and whoever could have one for them: every other member. (Who
    // the person is among them is their account's NUMBER, under whatever text a file names it.)
    let me = fold::number(user);
    let direct = members
        .iter()
        .filter(|m| fold::number(m) != me)
        .cloned()
        .collect();
    Team {
        id: joined.id.clone(),
        name: joined.name.clone(),
        people: members
            .iter()
            .map(|a| Person {
                account: a.clone(),
                name: named.get(a).cloned().unwrap_or_else(|| a.clone()),
            })
            .collect(),
        channels,
        direct,
        unread_from,
    }
}

/// A team's channels, as its files say them.
fn channels_held(team: &str) -> Vec<Channel> {
    with_held(team, |held| {
        let files: Vec<(&str, &Stored)> = held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
        fold::channels(&files)
    })
}

/// The threads of a team's channels that the person wrote in or is mentioned in.
fn threads_held(user: &str, team: &str, saved: &BTreeSet<String>) -> Vec<Found> {
    let Some(me) = fold::number(user) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for channel in channels_held(team) {
        found.extend(fold::threads_of(
            &channel.id,
            &folded_held(user, team, &channel.id, saved),
            me,
        ));
    }
    found
}

/// The lines of a team's channels that the person saved.
fn saved_held(user: &str, team: &str, saved: &BTreeSet<String>) -> Vec<Found> {
    let mut found = Vec::new();
    for channel in channels_held(team) {
        found.extend(
            folded_held(user, team, &channel.id, saved)
                .into_iter()
                .filter(|l| l.saved)
                .map(|line| Found {
                    conversation: channel.id.clone(),
                    line,
                    last: None,
                }),
        );
    }
    found
}

/// How long a conversation keeps its messages, and what of the person's own is past that.
fn history_held(user: &str, team: &str, conversation: &str) -> History {
    with_held(team, |held| {
        let (managers, changes) = limit_of(held, user, conversation);
        let line = fold::cutoff(&changes, psibase_client_plugin::rt::now_ms());
        let none = Vec::new();
        let mine: Vec<&Entry> = match conversation.strip_prefix('@') {
            Some(peer) => held
                .direct
                .get(&(user.to_string(), peer.to_string()))
                .unwrap_or(&none)
                .iter()
                .collect(),
            None => held
                .files
                .get(user)
                .map_or(&none, |f| &f.entries)
                .iter()
                .filter(|e| e.conv == conversation)
                .collect(),
        };
        History {
            days: fold::days_now(&changes),
            may_change: managers.iter().any(|m| m == user),
            managers,
            used_bytes: mine.iter().map(|e| psio::to_pssz(*e).len() as u64).sum(),
            past_limit: mine.iter().filter(|e| fold::past(e, line)).count() as u32,
        }
    })
}

fn checked_text(text: &str) -> Result<String> {
    let text = text.trim();
    if text.chars().count() > api::MAX_TEXT {
        return Err(Error::new(format!(
            "a message is at most {} characters",
            api::MAX_TEXT
        )));
    }
    Ok(text.to_string())
}

impl ApiHandler for Teams {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another account than before: nothing of the one before is kept. Then every team is read once, for
        // what waits for this one (`badge`).
        signed_in(&host::user());
        badge::look();
        // The person's key in this app, published for teammates to seal to: it rides a transaction they make
        // anyway (the host adds it), and nothing is sent for it alone. Until then first contact works.
        let _ = host::app_publish(host::publish_kind::PLAIN).await;
        Ok(())
    }

    async fn badge(&self) -> Result<pcp::badge::Badge> {
        me()?;
        // (Not before every team was read once: a value from half of them would be taken for the whole.)
        badge::started().await;
        let (of, value) = badge::now().await?;
        // (To this app's own view, and only while `of` is the account signed in: the library refuses the rest.)
        pcp::badge::answer(&of, value)
    }

    async fn unread(&self, team: String) -> Result<Vec<Unread>> {
        let user = me()?;
        let joined = joined(&team).await?;
        ensure_read(&joined).await?;
        read_directs(&joined).await;
        let me = rt::user_number().value;
        let mut all = Vec::new();
        for conversation in channels_of(&team).into_iter().chain(direct_of(me, &team)) {
            let count = unread_of(&user, &team, &conversation).await?.len() as u32;
            if count > 0 {
                all.push(Unread {
                    conversation,
                    count,
                });
            }
        }
        Ok(all)
    }

    async fn mark_read(&self, team: String, conversation: String, line: String) -> Result<bool> {
        let user = me()?;
        let joined = joined(&team).await?;
        let conversation = held_as(&joined, &conversation).await?;
        let all = folded(&joined, &conversation).await?;
        let held = marks_of(&user, &team, &conversation).await?;
        let me = rt::user_number().value;
        let Some(viewed) = fold::viewed(&all, &line, me, &held).filter(|viewed| *viewed != held)
        else {
            return Ok(false);
        };
        keep_marks(&user, &team, &conversation, &viewed).await?;
        live::say();
        badge::look();
        Ok(true)
    }

    async fn live(&self, query: Vec<u8>) -> Result<pcp::live::Live> {
        live::serve(query).await
    }

    async fn session(&self) -> Result<Session> {
        // (The name that is held; Profiles is not asked here: the page's first picture waits for this answer.)
        Ok(session_held(&me()?))
    }

    async fn names(&self, team: String) -> Result<bool> {
        me()?;
        let Some(joined) = own().await?.teams.into_iter().find(|t| t.id == team) else {
            return Ok(false);
        };
        ensure_read(&joined).await?;
        read_names(&members_of(&joined)).await
    }

    async fn teams(&self) -> Result<Vec<TeamRef>> {
        me()?;
        Ok(own()
            .await?
            .teams
            .into_iter()
            .map(|t| TeamRef {
                id: t.id,
                name: t.name,
            })
            .collect())
    }

    async fn team(&self, team: String) -> Result<Option<Team>> {
        let user = me()?;
        let Some(joined) = own().await?.teams.into_iter().find(|t| t.id == team) else {
            return Ok(None);
        };
        ensure_read(&joined).await?;
        Ok(Some(team_held(&user, &joined)))
    }

    async fn heard(&self, from: String, bytes: Vec<u8>) -> Result<bool> {
        use psibase_client_plugin::message::Messages;
        me()?;
        // WHO SENT IT, BY THEIR ACCOUNT'S NUMBER (`psibase_client_plugin::names`: compare numbers). The
        // sender's text is whatever the carrier hands the page, and an account whose name is a hashed one has
        // two texts: its name, as the members' files say it, and that of its number alone. The note is its
        // sender's under either. The person's own note (another page of theirs) is not news; text that is no
        // account's is nobody.
        let Some(sender) = fold::number(&from) else {
            return Ok(false);
        };
        if sender == rt::user_number().value || teams_client_api::TeamsWire::open(&bytes).is_err() {
            return Ok(false);
        }
        // Only the teams this page has read: the sender is known as a member from the members' own files.
        let mut taken = false;
        for team in own().await?.teams {
            let loaded = STATE.with(|s| s.borrow().held.contains_key(&team.id));
            let member = || {
                members_of(&team)
                    .iter()
                    .any(|member| fold::number(member) == Some(sender))
            };
            if !loaded || !member() {
                continue;
            }
            taken = true;
            if read_again(&team).await? {
                emit().changed(team.id.clone());
            }
        }
        Ok(taken)
    }

    async fn refresh(&self, team: String) -> Result<bool> {
        me()?;
        // (The person acted: what could not be read for an open query is tried again.)
        forget_failures();
        let joined = joined(&team).await?;
        let changed = read_again(&joined).await?;
        if changed {
            emit().changed(team);
        }
        Ok(changed)
    }

    async fn lines(&self, team: String, conversation: String) -> Result<Vec<Line>> {
        me()?;
        let joined = joined(&team).await?;
        let conversation = held_as(&joined, &conversation).await?;
        Ok(fold::shown(folded(&joined, &conversation).await?))
    }

    async fn thread(
        &self,
        team: String,
        conversation: String,
        root: String,
    ) -> Result<Option<Thread>> {
        me()?;
        let joined = joined(&team).await?;
        let conversation = held_as(&joined, &conversation).await?;
        Ok(fold::thread(&folded(&joined, &conversation).await?, &root))
    }

    async fn threads(&self, team: String) -> Result<Vec<Found>> {
        let user = me()?;
        let joined = joined(&team).await?;
        ensure_read(&joined).await?;
        Ok(threads_held(&user, &team, &saved_ids(&own().await?)))
    }

    async fn saved(&self, team: String) -> Result<Vec<Found>> {
        let user = me()?;
        let joined = joined(&team).await?;
        ensure_read(&joined).await?;
        Ok(saved_held(&user, &team, &saved_ids(&own().await?)))
    }

    async fn picture(&self, team: String, author: String, file: String) -> Result<Option<Vec<u8>>> {
        let user = me()?;
        let joined = joined(&team).await?;
        if !is_id(&file) || !is_account(&author) {
            return Err(Error::new("that is not a picture of this team"));
        }
        let Ok(secret) = secret_of(&joined) else {
            return Ok(None);
        };
        let context = picture_context(&team, &author, &file);
        let path = format!("f/{team}/{file}");
        let device = match fold::number(&author) {
            Some(number) => store().await.map(|store| (store, number)),
            None => None,
        };
        // WHAT THE DEVICE KEEPS OF IT is shown while it is what its owner still stores: the id of the stored
        // file is asked for, which reads nothing.
        let mut kept = false;
        if let Some((store, number)) = &device {
            if let Some(stored) = kept::picture(store, &team, *number, &file).await {
                match files().app_id_of(author.clone(), path.clone()).await? {
                    Some(id) if id == files::id_of(&stored) => {
                        return Ok(open_with(&secret, &context, &stored));
                    }
                    // Its owner took it out: it is kept no longer.
                    None => {
                        kept::erase_picture(store, &team, *number, &file).await;
                        return Ok(None);
                    }
                    // Another file is stored there now: that one is read.
                    Some(_) => kept = true,
                }
            }
        }
        let stored = if author == user {
            files().app_read(path).await?
        } else {
            files().app_read_of(author.clone(), path).await?
        };
        let picture = stored
            .as_ref()
            .and_then(|stored| open_with(&secret, &context, stored));
        // (Kept only where it opens: nothing else is a picture of this team.)
        if let Some((store, number)) = &device {
            match (&stored, &picture) {
                (Some(stored), Some(_)) => {
                    kept::put_picture(store, &team, *number, &file, stored).await
                }
                _ if kept => kept::erase_picture(store, &team, *number, &file).await,
                _ => {}
            }
        }
        Ok(picture)
    }

    async fn history(&self, team: String, conversation: String) -> Result<History> {
        let user = me()?;
        let joined = joined(&team).await?;
        let conversation = held_as(&joined, &conversation).await?;
        // (What is folded is read: a direct conversation's two files too.)
        folded(&joined, &conversation).await?;
        Ok(history_held(&user, &team, &conversation))
    }

    async fn set_history(&self, team: String, conversation: String, days: u32) -> Result<String> {
        let user = me()?;
        let joined = joined(&team).await?;
        let conversation = held_as(&joined, &conversation).await?;
        if !api::KEEP_DAYS.contains(&days) {
            return Err(Error::new(
                "messages are kept forever, or for 365, 90, 30, 7 or 1 days",
            ));
        }
        folded(&joined, &conversation).await?;
        let (managers, changes) = with_held(&team, |held| limit_of(held, &user, &conversation));
        if !managers.contains(&user) {
            return Err(Error::new(format!(
                "only {} can change how long messages are kept here",
                managers.join(" and ")
            )));
        }
        if fold::days_now(&changes) == days {
            return Ok("Nothing changed".to_string());
        }
        let text = if days == 0 {
            String::new()
        } else {
            days.to_string()
        };
        add_entry(
            &joined,
            &conversation,
            Entry {
                id: new_id()?,
                conv: conversation.clone(),
                at_ms: psibase_client_plugin::rt::now_ms(),
                kind: fold::KEEP,
                text,
                ..Entry::default()
            },
        )
        .await?;
        Ok(if days == 0 {
            "Messages are kept forever from now on".to_string()
        } else {
            format!(
                "Messages older than {days} {} are removed",
                if days == 1 { "day" } else { "days" }
            )
        })
    }

    async fn free_space(&self, team: String, conversation: String) -> Result<String> {
        let user = me()?;
        let joined = joined(&team).await?;
        let conversation = held_as(&joined, &conversation).await?;
        folded(&joined, &conversation).await?;
        room().await?;
        let device = store().await;
        let mut freed = 0usize;
        let mut pictures: Vec<String> = Vec::new();
        match conversation.strip_prefix('@') {
            Some(peer) => {
                // (In the file's turn, from before the limit is looked up until what was stored is held: a
                // message that is being sent is neither written over nor writes over this, `turn`.)
                let _turn = turn(&user, format!("d/{team}/{peer}")).await;
                let line = with_held(&team, |held| line_of(held, &user, &conversation));
                // (Every part as the folder lists it now: `listed_parts`.)
                let listed = listed_parts(&user, format!("d/{team}/{peer}")).await?;
                let store = DirectFileOf::new(&joined, &user, peer, Some(&listed), device.as_ref());
                let (held, _) = held_direct(&joined, &user, peer).await;
                store.knows(held.first());
                let mut mine = read_listed(&store, held, &listed).await?;
                for n in 0..mine.len() {
                    // (A part that is stored again has what this instance stored into it and it lacks put
                    // back, as by any storing: `put_back`.)
                    let mut entries = mine[n].what.entries.clone();
                    let wrote = wrote(&user, &team, Some(peer), n);
                    put_back(&mut entries, wrote.as_deref(), |e| fold::past(e, line));
                    let (stay, gone) = fold::sweep(&entries, &|_| line);
                    if gone.is_empty() {
                        continue;
                    }
                    let mut part = mine[n].what.clone();
                    part.entries = stay;
                    // A part that was full stays closed, however little is left in it: nothing is ever added to it.
                    part.v = if mine[n].full { fold::CLOSED } else { 1 };
                    let (id, full) = parts::Store::put(&store, n, &part).await?;
                    forget(&user, &team, Some(peer), &gone);
                    freed += gone.iter().map(|e| psio::to_pssz(e).len()).sum::<usize>();
                    pictures.extend(gone.into_iter().flat_map(|e| e.pictures).map(|p| p.file));
                    mine[n] = Part {
                        what: part,
                        id,
                        full,
                    };
                }
                // (The folder's id is not known from here on, and the storing counts: as in `change_direct`.)
                stored_direct(&user, &team, peer, mine);
            }
            None => {
                // (In the file's turn: as for one teammate, above.)
                let _turn = turn(&user, format!("t/{team}")).await;
                let lines = lines_of(&joined);
                // (Every part as the folder lists it now: `listed_parts`.)
                let listed = listed_parts(&user, format!("t/{team}")).await?;
                let store = TeamFile {
                    team: &joined,
                    account: &user,
                    listed: Some(&listed),
                    device: device.as_ref(),
                    another: Cell::new(false),
                };
                let (held, _) = held_file(&joined, &user);
                let mut mine = read_listed(&store, held, &listed).await?;
                for n in 0..mine.len() {
                    // (A part that is stored again has what this instance stored into it and it lacks put
                    // back, as by any storing: `put_back`.)
                    let mut entries = mine[n].what.entries.clone();
                    let wrote = wrote(&user, &team, None, n);
                    put_back(&mut entries, wrote.as_deref(), |e| is_past(&lines, e));
                    // The parts that hold something of THIS conversation past its limit; what they hold of
                    // other channels past theirs goes in the same storing.
                    let (stay, gone) =
                        fold::sweep(&entries, &|conv| lines.get(conv).copied().unwrap_or(0));
                    if !gone.iter().any(|e| e.conv == conversation) {
                        continue;
                    }
                    let mut part = mine[n].what.clone();
                    part.entries = stay;
                    part.v = if mine[n].full { fold::CLOSED } else { 1 };
                    let (id, full) = parts::Store::put(&store, n, &part).await?;
                    forget(&user, &team, None, &gone);
                    freed += gone.iter().map(|e| psio::to_pssz(e).len()).sum::<usize>();
                    pictures.extend(gone.into_iter().flat_map(|e| e.pictures).map(|p| p.file));
                    mine[n] = Part {
                        what: part,
                        id,
                        full,
                    };
                }
                // (The folder's id is not known from here on, and the storing counts: as in `change`.)
                stored_own(&user, &team, mine);
            }
        }
        // The pictures that went with what was taken out: nothing else names them.
        let count = pictures.len();
        for file in pictures {
            if is_id(&file) {
                files().app_remove(format!("f/{team}/{file}")).await?;
                // (And it is kept on this device no longer.)
                if let (Some(device), Some(number)) = (device.as_ref(), fold::number(&user)) {
                    kept::erase_picture(device, &team, number, &file).await;
                }
            }
        }
        live::say();
        emit().changed(team);
        Ok(match (freed, count) {
            (0, _) => "Nothing of yours here is past the limit".to_string(),
            (_, 0) => format!("Freed about {} of your storage", kilobytes(freed)),
            (_, 1) => format!(
                "Freed about {} of your storage and one picture",
                kilobytes(freed)
            ),
            _ => format!(
                "Freed about {} of your storage and {count} pictures",
                kilobytes(freed)
            ),
        })
    }

    async fn send(
        &self,
        team: String,
        conversation: String,
        message: NewMessage,
    ) -> Result<String> {
        let user = me()?;
        let joined = joined(&team).await?;
        ensure_read(&joined).await?;
        let conversation = held_as(&joined, &conversation).await?;
        let text = checked_text(&message.text)?;
        if text.is_empty() && message.pictures.is_empty() {
            return Err(Error::new("there is nothing to send"));
        }
        if message.pictures.len() > api::MAX_PICTURES {
            return Err(Error::new(format!(
                "at most {} pictures go with one message",
                api::MAX_PICTURES
            )));
        }
        if !message.parent.is_empty() && !is_id(&message.parent) {
            return Err(Error::new("that is not a message to answer"));
        }
        let members = members_of(&joined);
        let mut pictures = Vec::new();
        if !message.pictures.is_empty() {
            room().await?;
        }
        for picture in message.pictures {
            if picture.bytes.len() > api::MAX_PICTURE
                || !matches!(
                    picture.mime.as_str(),
                    "image/png" | "image/jpeg" | "image/webp"
                )
            {
                return Err(Error::new(format!(
                    "{} is not a picture that can be sent: PNG, JPEG or WebP, at most {} KB",
                    picture.name,
                    api::MAX_PICTURE / 1024
                )));
            }
            let file = new_id()?;
            let sealed = seal_with(
                &secret_of(&joined)?,
                &random()?,
                &picture_context(&team, &user, &file),
                &picture.bytes,
            )?;
            files()
                .app_write(format!("f/{team}/{file}"), sealed)
                .await?;
            pictures.push(StoredPicture {
                name: picture.name.chars().take(80).collect(),
                mime: picture.mime,
                file,
                width: picture.width,
                height: picture.height,
            });
        }
        let entry = Entry {
            id: new_id()?,
            conv: conversation.clone(),
            at_ms: psibase_client_plugin::rt::now_ms(),
            kind: fold::TEXT,
            text,
            mentions: message
                .mentions
                .into_iter()
                .filter(|m| members.contains(m))
                .collect(),
            pictures,
            parent: message.parent,
            also: message.also,
            ..Entry::default()
        };
        let id = entry.id.clone();
        add_entry(&joined, &conversation, entry).await?;
        Ok(id)
    }

    async fn edit(
        &self,
        team: String,
        conversation: String,
        line: String,
        text: String,
    ) -> Result<String> {
        let user = me()?;
        let joined = joined(&team).await?;
        let conversation = held_as(&joined, &conversation).await?;
        let text = checked_text(&text)?;
        let all = folded(&joined, &conversation).await?;
        let Some(target) = all.iter().find(|l| l.id == line) else {
            return Err(Error::new("that message is not here"));
        };
        if target.author != user {
            return Err(Error::new("only its author changes a message"));
        }
        let members = members_of(&joined);
        let mentions = text
            .split_whitespace()
            .filter_map(|w| w.strip_prefix('@'))
            .map(|w| {
                w.trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
                    .to_string()
            })
            .filter(|m| members.contains(m))
            .collect();
        add_entry(
            &joined,
            &conversation,
            Entry {
                id: new_id()?,
                conv: conversation.clone(),
                at_ms: psibase_client_plugin::rt::now_ms(),
                kind: fold::EDIT,
                target: line,
                text,
                mentions,
                ..Entry::default()
            },
        )
        .await?;
        Ok("Changed".to_string())
    }

    async fn react(
        &self,
        team: String,
        conversation: String,
        line: String,
        emoji: String,
    ) -> Result<String> {
        let user = me()?;
        let joined = joined(&team).await?;
        let conversation = held_as(&joined, &conversation).await?;
        if emoji.is_empty() || emoji.len() > 32 {
            return Err(Error::new("that is not a reaction"));
        }
        let all = folded(&joined, &conversation).await?;
        let Some(target) = all.iter().find(|l| l.id == line) else {
            return Err(Error::new("that message is not here"));
        };
        let on = !target
            .reactions
            .iter()
            .any(|r| r.emoji == emoji && r.by.contains(&user));
        add_entry(
            &joined,
            &conversation,
            Entry {
                id: new_id()?,
                conv: conversation.clone(),
                at_ms: psibase_client_plugin::rt::now_ms(),
                kind: fold::REACT,
                target: line,
                emoji,
                on,
                ..Entry::default()
            },
        )
        .await?;
        Ok(if on { "Added" } else { "Taken back" }.to_string())
    }

    async fn save(&self, team: String, line: String, on: bool) -> Result<String> {
        let user = me()?;
        joined(&team).await?;
        if !is_id(&line) {
            return Err(Error::new("that is not a message"));
        }
        // (In the record's turn, from before it is read until what was stored is held: `turn`.)
        let _turn = turn(&user, OWN_FILE.to_string()).await;
        let mut own = own().await?;
        own.saved.retain(|id| *id != line);
        if on {
            own.saved.push(line);
        }
        own_store(own).await?;
        emit().changed(team);
        Ok(if on { "Saved" } else { "No longer saved" }.to_string())
    }

    async fn create_team(&self, name: String) -> Result<String> {
        let user = me()?;
        let name = name.trim().to_string();
        if name.is_empty()
            || name.chars().count() > api::MAX_TEAM_NAME
            || name.chars().any(|c| c.is_control())
        {
            return Err(Error::new(format!(
                "a team's name is 1 to {} characters",
                api::MAX_TEAM_NAME
            )));
        }
        let joined = Joined {
            id: new_id()?,
            name,
            secret: random::<32>()?.to_vec(),
            members: Vec::new(),
        };
        {
            // (In the record's turn, from before it is read until what was stored is held: `turn`.)
            let _turn = turn(&user, OWN_FILE.to_string()).await;
            let mut own = own().await?;
            own.teams.push(joined.clone());
            own_store(own).await?;
        }
        let at_ms = psibase_client_plugin::rt::now_ms();
        change(&joined, |mine| {
            Ok(mine.channels.push(StoredChannel {
                id: GENERAL.into(),
                name: GENERAL.into(),
                about: "For the whole team".into(),
                at_ms,
            }))
        })
        .await?;
        held_mut(&user, &joined.id, |held| held.read = true);
        emit().teams_changed();
        Ok(joined.id)
    }

    async fn create_channel(
        &self,
        team: String,
        name: String,
        about: String,
        keep_days: u32,
    ) -> Result<String> {
        me()?;
        let joined = joined(&team).await?;
        if !is_channel_name(&name) {
            return Err(Error::new(
                "a channel's name is lower-case letters, digits and hyphens",
            ));
        }
        if !api::KEEP_DAYS.contains(&keep_days) {
            return Err(Error::new(
                "messages are kept forever, or for 365, 90, 30, 7 or 1 days",
            ));
        }
        if about.chars().count() > api::MAX_ABOUT {
            return Err(Error::new(format!(
                "what a channel is for is at most {} characters",
                api::MAX_ABOUT
            )));
        }
        read_team(&joined).await?;
        let taken = with_held(&team, |held| {
            let files: Vec<(&str, &Stored)> =
                held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
            fold::channels(&files).iter().any(|c| c.id == name)
        });
        if taken {
            return Err(Error::new(format!(
                "There is a channel named {name} already"
            )));
        }
        let at_ms = psibase_client_plugin::rt::now_ms();
        let limit = match keep_days {
            0 => None,
            days => Some(Entry {
                id: new_id()?,
                conv: name.clone(),
                at_ms,
                kind: fold::KEEP,
                text: days.to_string(),
                ..Entry::default()
            }),
        };
        change(&joined, |mine| {
            mine.channels.push(StoredChannel {
                id: name.clone(),
                name: name.clone(),
                about: about.trim().to_string(),
                at_ms,
            });
            mine.entries.extend(limit);
            Ok(())
        })
        .await?;
        Ok(name)
    }

    async fn invite(&self, team: String, account: String) -> Result<String> {
        let user = me()?;
        let joined = joined(&team).await?;
        if !is_account(&account) {
            return Err(Error::new(format!("\"{account}\" is not an account name")));
        }
        ensure_read(&joined).await?;
        let members = members_of(&joined);
        if members.contains(&account) {
            return Err(Error::new(format!("{account} is already on the team")));
        }
        if members.len() >= api::MAX_MEMBERS {
            return Err(Error::new(format!(
                "a team has at most {} members",
                api::MAX_MEMBERS
            )));
        }
        room().await?;
        let invite = Invite {
            team: joined.id.clone(),
            name: joined.name.clone(),
            secret: joined.secret.clone(),
            members,
        };
        let boxed = box_for(&account, INVITE_CONTEXT, &psio::to_pssz(&invite)).await?;
        // The invitations to one account are one file: this one beside those to other teams.
        let path = format!("i/{account}");
        {
            // (In the file's turn, from before it is read until it is stored: `turn`.)
            let _turn = turn(&user, path.clone()).await;
            let mut all: Vec<Boxed> = files()
                .app_read(path.clone())
                .await?
                .and_then(|bytes| psio::from_pssz::<Vec<Boxed>>(&bytes).ok())
                .unwrap_or_default();
            all.push(boxed);
            if all.len() > 16 {
                all.remove(0);
            }
            files().app_write(path, psio::to_pssz(&all)).await?;
        }
        change(&joined, |mine| {
            if !mine.members.contains(&account) {
                mine.members.push(account.clone());
            }
            Ok(())
        })
        .await?;
        Ok(format!(
            "{account} was invited to {}. Tell them to join from {user}.",
            joined.name
        ))
    }

    async fn join(&self, inviter: String) -> Result<String> {
        let user = me()?;
        if !is_account(&inviter) {
            return Err(Error::new(format!("\"{inviter}\" is not an account name")));
        }
        let boxes: Vec<Boxed> = files()
            .app_read_of(inviter.clone(), format!("i/{user}"))
            .await?
            .and_then(|bytes| psio::from_pssz::<Vec<Boxed>>(&bytes).ok())
            .unwrap_or_default();
        // (In the record's turn, from before it is read until what was stored is held: `turn`.)
        let _turn = turn(&user, OWN_FILE.to_string()).await;
        let mut own = own().await?;
        let mut newest = None;
        for boxed in boxes.iter().rev().take(16) {
            let Some(invite) = unbox(boxed, INVITE_CONTEXT)
                .await?
                .and_then(|plain| psio::from_pssz::<Invite>(&plain).ok())
            else {
                continue;
            };
            if !is_id(&invite.team)
                || invite.secret.len() != 32
                || own.teams.iter().any(|t| t.id == invite.team)
            {
                continue;
            }
            let mut members: Vec<String> = invite
                .members
                .into_iter()
                .filter(|m| is_account(m))
                .take(api::MAX_MEMBERS)
                .collect();
            if !members.contains(&inviter) {
                members.push(inviter.clone());
            }
            newest.get_or_insert(invite.team.clone());
            own.teams.push(Joined {
                id: invite.team,
                name: invite.name.chars().take(api::MAX_TEAM_NAME).collect(),
                secret: invite.secret,
                members,
            });
        }
        let Some(team) = newest else {
            return Err(Error::new(format!(
                "{inviter} has no new invitation for you"
            )));
        };
        own_store(own).await?;
        emit().teams_changed();
        Ok(team)
    }
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Teams, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WHO THE PERSON IS AMONG A TEAM'S MEMBERS IS THEIR ACCOUNT'S NUMBER: the team's record names them
    /// by their name, and they are not their own teammate whichever text of the account they are
    /// asked for under.
    #[test]
    fn the_person_is_not_their_own_teammate_under_either_text_of_their_account() {
        const NAME: &str = "alexandra-whitfield-4821";
        let numbered = psibase_client_plugin::names::AccountNumber::from_text(NAME)
            .unwrap()
            .text();
        assert!(numbered.starts_with('#'));
        let joined = Joined {
            id: "t".to_string(),
            name: "Garden".to_string(),
            members: vec![NAME.to_string(), "bobby-7302".to_string()],
            ..Joined::default()
        };
        for user in [NAME, numbered.as_str()] {
            assert_eq!(
                team_held(user, &joined).direct,
                ["bobby-7302"],
                "asked for as {user}"
            );
        }
    }

    #[test]
    fn what_is_sealed_with_a_team_s_secret_opens_only_with_it_and_for_its_place() {
        let (secret, other) = ([7u8; 32], [8u8; 32]);
        let sealed = seal_with(
            &secret,
            &[1u8; 32],
            &file_context("t", "alice", 0),
            b"hello",
        )
        .unwrap();
        assert_eq!(
            open_with(&secret, &file_context("t", "alice", 0), &sealed).as_deref(),
            Some(&b"hello"[..])
        );
        assert_eq!(
            open_with(&other, &file_context("t", "alice", 0), &sealed),
            None
        );
        // Another member's place: a file copied under another name is not that member's word.
        assert_eq!(
            open_with(&secret, &file_context("t", "bob", 0), &sealed),
            None
        );
        // Another part's place: a part copied under another number is not that part.
        assert_eq!(
            open_with(&secret, &file_context("t", "alice", 1), &sealed),
            None
        );
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(
            open_with(&secret, &file_context("t", "alice", 0), &changed),
            None
        );
        assert!(!sealed.windows(5).any(|w| w == b"hello"));
    }

    #[test]
    fn two_storings_under_one_secret_never_use_one_key() {
        let secret = [7u8; 32];
        let a = seal_with(&secret, &[1u8; 32], "c", b"same words").unwrap();
        let b = seal_with(&secret, &[2u8; 32], "c", b"same words").unwrap();
        assert_ne!(a[32..], b[32..]);
        assert_ne!(one_time(&secret, &[1u8; 32]), one_time(&secret, &[2u8; 32]));
    }

    #[test]
    fn names_are_held_to_their_forms() {
        assert!(
            is_account("alice")
                && is_account("a-1")
                && !is_account("Alice")
                && !is_account("1a")
                && !is_account("a/b")
                && !is_account("")
        );
        assert!(
            is_channel_name("design-2")
                && !is_channel_name("Design")
                && !is_channel_name("a b")
                && !is_channel_name("../x")
        );
        assert!(is_id(&"0f".repeat(16)) && !is_id("0f") && !is_id(&"0G".repeat(16)));
    }
}
