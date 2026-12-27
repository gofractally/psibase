//! THE QUIET RENEWAL OF THE HOME'S OWN SIGN-IN.
//!
//! A node gives a token at sign-in and takes it for a while: until the
//! account's key is replaced, or until the token's time is over. A request
//! that carried the token is then answered 401 or 403. That is no error to
//! put before anybody while this terminal holds the account's key open:
//! the host signs in again, as a person's `clpsi login` does and with the
//! same key, keeps the token the node gives, and sends the request again,
//! ONCE. The plugin has its answer and is told nothing of it; the person is
//! asked nothing.
//!
//! Where that cannot be done, the request ends in the sign-in, never in a
//! sentence of the node client's:
//!
//! - THE NODE REFUSES THE SIGN-IN (its "Login failed" and nothing else:
//!   [`crate::node::KEY_REFUSED`]): the key is not the account's any more.
//!   The plugin is told `key-replaced`, and the terminals say so and bring
//!   up the sign-in screen ([`Driver::key_replaced`]).
//! - THE KEY IS LOCKED: nothing is signed, and NOBODY IS ASKED A
//!   PASSPHRASE for it (the vault is asked whether the key is open, and
//!   nothing else). The plugin is told `not-signed-in`, and the terminals
//!   say that the network no longer takes the sign-in and bring up the
//!   sign-in screen ([`Driver::sign_in_ended`]).
//! - THE SIGN-IN COULD NOT BE MADE for another reason (the node was not
//!   reached, the account's keys could not be read): the plugin is told
//!   `not-signed-in`, nothing is kept and no screen comes up; the next
//!   refused request tries again.
//! - NOBODY IS SIGNED IN, or the session names no key: there is no sign-in
//!   of the home's to renew. As before: `not-signed-in`.
//!
//! WHICH REQUESTS: a client plugin's reads of its own service (`query`,
//! `read`, `read_at`: [`Driver::read_answered`]). The renewal itself is
//! one sign-in at a time in a process: reads that are refused while it is
//! made wait for it, and each is sent again once.
//!
//! ONE READ GOES OUT AT MOST THREE TIMES, AND THIS PROCESS SIGNS IN FOR IT
//! AT MOST ONCE: with the token it had; with a token taken from the home's
//! file, where another terminal renewed the sign-in meanwhile (that one's
//! time may be over too, and this process has signed nothing yet); and
//! with the token this process's own sign-in was given ([`Again`]).
//!
//! A RENEWAL THAT DID NOT HELP. The node gave a token at the sign-in and
//! refuses the read sent again with it, as it refused the first. Nothing
//! this terminal can sign mends that: the plugin is told `not-signed-in`,
//! AND NO FURTHER SIGN-IN IS MADE BY THIS PROCESS FOR THAT SIGN-IN
//! ([`Stop`]). Otherwise a node that gives tokens it does not take would
//! have a terminal sign once for every read a plugin makes, under a bar
//! that says its person is signed in.
//!
//! THE STOP IS FOR THE SIGN-IN (its number), NOT FOR A TOKEN: whatever
//! token this client comes to hold, it stands. A node's key for tokens is
//! its own, so "a node that gives tokens it does not take" is an ordinary
//! state, and so are two terminals on one home: were the stop lifted by
//! another token in the home's file, each terminal's renewal would lift
//! the other's stop, and the two would sign in turn about for as long as
//! a plugin reads. While it stands, a refused read may go out ONCE more,
//! with a token of the file's that it did not carry (another terminal's
//! renewal: a send signs nothing), and is told at once otherwise. The
//! terminals say that the network no longer takes the sign-in and bring
//! up the sign-in screen ([`Driver::sign_in_ended`]), once for the stop:
//! when a read is told under it and this client holds nothing left to
//! try. WHAT LIFTS IT: a read that was refused for the sign-in and is
//! ANSWERED on its send again (the node takes a token again), and a
//! person's new sign-in (another number). Not an answer to a first send:
//! a node whose gate is off answers a token it no longer takes too, as
//! nobody. So, for one sign-in of a person, on a node that takes no
//! token, THIS PROCESS SIGNS IN ONCE, however many tokens the home's
//! other terminals write and however many reads plugins make.
//!
//! NO SECOND SIGN-IN ON A TOKEN NOTHING IS KNOWN OF YET. From the sign-in
//! until the node answers a read sent again with the token it gave, there
//! is no verdict on that token, and no stop. A read that went with it and
//! is refused in that time makes no sign-in: it is sent ONCE MORE with the
//! same token (a send signs nothing), for the last time, and what the
//! node answers it is a verdict of its own. It does not wait for the
//! other read's answer: a request has no time limit, and a wait that can
//! have no end is worse than one more send of a refused token. So such a
//! read goes out twice at most with that token, and nothing is signed for
//! it. Two corners are left as they are. A node that never answers the
//! ONLY read sent again, with no other read refused in that token's whole
//! life: the first refusal when its time is over is sent once more,
//! refused, and ends in the stop and the sign-in screen, where a renewal
//! would have mended it. And two terminals on one home at a node that
//! takes no token: a read refused with this process's token and then with
//! the other terminal's newer one, before there is a verdict, makes a
//! second sign-in here; the next verdict stops it.
//!
//! A RENEWAL IS NO PERSON'S SIGN-IN. The home's session file keeps the
//! number of the sign-in a person made ([`crate::config::Session::sign_in`]);
//! a renewal writes the new token and leaves the number, so no terminal of
//! the home takes it for somebody signing in again
//! ([`Driver::look_at_session`]), and a broker process goes on taking the
//! terminals that come to it (its settings name which sign-in it is, never
//! the token).
//!
//! THE TOKEN HAS ONE HOLDER ([`crate::node::Held`]). A renewal, and a look
//! that takes another terminal's, WRITE it there, and whatever sends the
//! token reads it there when it sends: an app's file fetched after, the
//! event socket's next connection, the home's side of a carry. None of
//! them keeps a copy. (A read's own client holds the token it went with,
//! alone: the node's refusal is of that token. A sign-in is made as
//! nobody.)

use super::{told_the_plugin, Driver, Msg};
use crate::config::{Home, Session, WhichSignIn};
use crate::node::{Node, QueryRefused};
use crate::vaultd::VaultClient;
use anyhow::{anyhow, Result};
use psibase::AccountNumber;
use psibase_broker::broker::{Broker, HostCall};
use psibase_client_plugin::{failure, kind};
use std::collections::HashMap;

/// What the renewal keeps between its steps.
#[derive(Default)]
pub(super) struct Renewal {
    /// A sign-in is being made, on a thread of its own: the reads that
    /// wait for it, each to be sent again when it has its answer. None: no
    /// sign-in is being made.
    waiting: Option<Vec<HostCall>>,
    /// The reads that were sent again, by the broker's number of the call,
    /// each with whose token it went ([`Again`]).
    again: HashMap<u64, Again>,
    /// The token the last sign-in of this process's was given: what tells
    /// a token of this process's own renewal from one taken from the
    /// home's file.
    given: Option<String>,
    /// NO VERDICT YET on that token: the node gave it at a sign-in, and
    /// has not said since whether it takes it. Set when the token is given
    /// ([`Driver::renewed`]). Ended by the first verdict: REFUSED, a read
    /// sent again with this process's own token that the node refuses for
    /// the sign-in ([`Driver::did_not_help`]); ANSWERED, a refused read
    /// the node answers on its send again ([`Driver::read_answered`],
    /// where the stop is lifted). While it is so, a read refused with
    /// that token makes no sign-in: it is sent once more
    /// ([`Driver::not_taken`], step 4).
    ///
    /// THE REFUSAL HAS TO END IT, though it sets the stop and step 2 comes
    /// before step 4: the stop is for one sign-in of a person, and a
    /// session that notes nothing of the home's file (a command's run)
    /// goes on holding the given token when a person signs in anew. Its
    /// next refused read is to be renewed for, not sent once more with a
    /// token the node refused already.
    ///
    /// IT IS ENDED BY THE ANSWER THAT LIFTS THE STOP. Whose token that
    /// send went with is not asked, for the two cases cannot differ:
    /// after a send with a token of the file's this client holds that
    /// token, and step 4 is for the given one alone; and a session that
    /// notes nothing of the file never sends with a token of the file's.
    /// A comparison there could be held by no test: it is not written.
    no_verdict: bool,
    /// A RENEWAL OF THIS PROCESS'S DID NOT HELP ([`Stop`]). None: none
    /// did, or what it stopped was lifted.
    stop: Option<Stop>,
}

/// THE STOP a renewal that did not help sets ([`Driver::did_not_help`]):
/// while this session is the sign-in it stands for
/// ([`Driver::stop_stands`]), this process makes no sign-in of its own.
struct Stop {
    /// The sign-in it stands for ([`Driver::own_sign_in`]): a person's new
    /// sign-in is another, by its number.
    which: Option<WhichSignIn>,
    /// The terminals were led to the sign-in for it: once
    /// ([`Driver::lead_once`]).
    led: bool,
}

/// With whose token a read was sent again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Again {
    /// One taken from the home's file: another terminal renewed the
    /// sign-in. This process has signed nothing for the read: refused for
    /// the sign-in, it goes on to this process's own sign-in (unless a
    /// renewal of its own did not help already: [`Stop`]).
    TheFiles,
    /// The one a sign-in of this process's was given. THE LAST SEND: what
    /// the node answers it is the plugin's answer, whatever it is.
    OurOwn,
}

/// What became of the sign-in a renewal made ([`Msg::Renewed`]).
pub enum Renewed {
    /// The node gave a token. (It is in the home's session file already,
    /// where that still says this session: [`kept`].)
    Token(String),
    /// The node does not take the key for the account: it was replaced.
    Refused,
    /// The sign-in could not be made, and nothing says the key is not the
    /// account's: why, for whoever develops.
    NotMade(String),
}

/// How a plugin is told that the network no longer takes the sign-in its
/// read was made with ([`crate::node::sign_in_not_taken`]).
fn not_taken() -> anyhow::Error {
    anyhow!("{}", crate::node::sign_in_not_taken())
}

impl Driver {
    /// A PLUGIN'S READ OF ITS OWN SERVICE HAS ITS ANSWER (`query`, `read`,
    /// `read_at`): the word of the read's task to the loop ([`Msg::Read`]).
    /// `carried`: the token the request went with. `result`: the answer as
    /// the plugin is to have it, or why there is none, as the node client
    /// said it.
    ///
    /// Answered, or refused for a reason that is not the sign-in's: the
    /// plugin has it, in the host's words ([`told_the_plugin`]). (A read
    /// that was refused for the sign-in and is ANSWERED on its send again:
    /// the node takes a token again, which lifts what a renewal that did
    /// not help stopped ([`Stop`]), and "no verdict yet" is over with it.
    /// An answer to a FIRST send does neither: a door open to anybody
    /// answers a token the node does not take. A send again that fails
    /// otherwise says nothing of the token either.)
    /// REFUSED BECAUSE OF THE SIGN-IN (401, 403:
    /// [`QueryRefused::of_the_sign_in`]):
    ///
    /// - a read that went out once: the sign-in is renewed and the read
    ///   sent again ([`Driver::not_taken`]);
    /// - a read that was sent again with a token taken from the home's
    ///   file: the same, and this time by this process's own sign-in;
    /// - a read that was sent again with the token this process's own
    ///   sign-in was given: the plugin is told, no second sign-in is made
    ///   for it, and THE RENEWAL DID NOT HELP ([`Driver::did_not_help`]).
    pub(super) fn read_answered(
        &mut self,
        call: HostCall,
        carried: Option<String>,
        result: Result<Vec<u8>>,
    ) {
        let again = self.renewal.again.remove(&call.id);
        let of_the_sign_in = result
            .as_ref()
            .err()
            .and_then(|error| error.downcast_ref::<QueryRefused>())
            .is_some_and(QueryRefused::of_the_sign_in);
        if !of_the_sign_in {
            if again.is_some() && result.is_ok() {
                self.renewal.stop = None;
                self.renewal.no_verdict = false;
            }
            return self.done(call.id, result.map_err(told_the_plugin));
        }
        match again {
            None => self.not_taken(call, carried, false),
            Some(Again::TheFiles) => self.not_taken(call, carried, true),
            Some(Again::OurOwn) => {
                self.did_not_help(carried);
                self.done(call.id, result.map_err(told_the_plugin))
            }
        }
    }

    /// THE NODE DID NOT TAKE THE TOKEN a read went with (`carried`).
    /// `with_the_files`: the read was sent again already, with a token
    /// taken from the home's file, and that is the one refused now.
    ///
    /// In this order:
    ///
    /// 1. The home's session file is looked at, as before a transaction
    ///    reaches the key: for a session another process ended nothing is
    ///    signed ([`Driver::look_at_session`]).
    /// 2. A renewal of this process's did not help for this sign-in
    ///    ([`Driver::stop_stands`]): NO SIGN-IN IS MADE. Where this client
    ///    holds a token of the file's that the read did not carry (another
    ///    terminal's renewal; not the one this process's own sign-in was
    ///    given), and the read was not sent again already, it is sent
    ///    again with that one, once: a send signs nothing. Otherwise the
    ///    plugin is told, at once, and the terminals are led to the
    ///    sign-in ([`Driver::lead_once`]): nothing is left to try.
    /// 3. This client holds ANOTHER token by now than the read carried: a
    ///    renewal came between (this process's, or another terminal's,
    ///    which the look just took). The read is sent again with that one,
    ///    and no sign-in is made. A read that went out with a token of the
    ///    file's already is sent again only with this process's own.
    /// 4. This client holds the token its own sign-in was given (so the
    ///    read went with that one: step 3), AND THERE IS NO VERDICT ON IT
    ///    YET (no read sent again was answered, or refused with it). NO
    ///    SECOND SIGN-IN IS MADE on a token nothing is known of: the read
    ///    goes ONCE MORE with the same token (a send signs nothing), as this
    ///    process's own and for the last time. What the node answers that
    ///    send is the read's answer, and a verdict of its own: refused, the
    ///    renewal did not help ([`Driver::did_not_help`]); answered, the
    ///    node takes the token. The read does not wait for the other's
    ///    answer: a request has no time limit, and one the node never
    ///    answers would hold every later read with it. (A read refused
    ///    with a token of the file's is not this step's: it goes on.)
    /// 5. A sign-in is being made: the read waits for it with the others.
    /// 6. Nobody is signed in (the token was a guest's, or there was none),
    ///    or the session names no key: there is nothing to renew.
    /// 7. The key is locked: nothing is signed and nobody is asked; the
    ///    terminals lead to the sign-in ([`Driver::sign_in_ended`]).
    /// 8. Otherwise the sign-in is made, on a thread of its own, and its
    ///    answer comes as a message ([`Driver::renewed`]).
    fn not_taken(&mut self, call: HostCall, carried: Option<String>, with_the_files: bool) {
        if self.look_at_session() {
            return self.done(call.id, Err(not_taken()));
        }
        let held = self.node.token.get();
        if self.stop_stands() {
            let untried = held.is_some() && held != carried && held != self.renewal.given;
            if untried && !with_the_files {
                return self.send_again(call);
            }
            self.lead_once();
            return self.done(call.id, Err(not_taken()));
        }
        let another = held.is_some() && held != carried;
        let own = held == self.renewal.given;
        if another && (own || !with_the_files) {
            return self.send_again(call);
        }
        if self.renewal.no_verdict && own {
            return self.send_again(call);
        }
        if let Some(waiting) = self.renewal.waiting.as_mut() {
            return waiting.push(call);
        }
        let (Some(key), Some(_), false, Ok(user)) = (
            self.key.clone(),
            carried,
            self.user.is_empty(),
            AccountNumber::from_exact(&self.user),
        ) else {
            return self.done(call.id, Err(not_taken()));
        };
        if !self.vault.is_unlocked(&key) {
            self.sign_in_ended();
            return self.done(call.id, Err(not_taken()));
        }
        self.renewal.waiting = Some(vec![call]);
        let which = self.own_sign_in();
        // (The sign-in is made as nobody: the token the node no longer
        // takes is not sent with it, and the session's holder is as it is
        // until the node gives another.)
        let (node, vault, tx, account, chain, home) = (
            self.node.as_nobody(),
            self.vault.clone(),
            self.tx.clone(),
            self.user.clone(),
            self.chain.clone(),
            self.home.clone(),
        );
        // (On a thread of its own: a broker is not sent between threads.
        // And the token is written from there, not from the loop: whoever
        // writes the home's session tells the home's broker processes, this
        // one among them, and waits for them a bounded time.)
        std::thread::spawn(move || {
            let outcome = sign_in_again(&node, &vault, user, &account, &chain, &key);
            if let Renewed::Token(token) = &outcome {
                kept(&home, which.as_ref(), token);
            }
            let _ = tx.send(Msg::Renewed(outcome));
        });
    }

    /// THE SIGN-IN A RENEWAL MADE HAS ITS ANSWER ([`Msg::Renewed`]), and
    /// the reads that waited for it have theirs:
    ///
    /// - a token: this client holds it from now on, and each read is sent
    ///   again, for the last time;
    /// - refused: each plugin is told that the account's key was replaced
    ///   ([`super::KEY_WAS_REPLACED`]), which leads the terminals to the
    ///   sign-in ([`Driver::done`]);
    /// - not made: each plugin is told that the network no longer takes
    ///   the sign-in. Nothing is kept: the next refused read tries again.
    pub(super) fn renewed(&mut self, outcome: Renewed) {
        let waiting = self.renewal.waiting.take().unwrap_or_default();
        match outcome {
            Renewed::Token(token) => {
                self.renewal.given = Some(token.clone());
                self.renewal.no_verdict = true;
                self.node.token.set(Some(token));
                for call in waiting {
                    self.send_again(call);
                }
            }
            Renewed::Refused => {
                for call in waiting {
                    let replaced = failure(kind::KEY_REPLACED, super::KEY_WAS_REPLACED);
                    self.done(call.id, Err(anyhow!("{replaced}")));
                }
            }
            Renewed::NotMade(why) => {
                crate::dev_log(&format!(
                    "{}: the sign-in the network no longer takes was not renewed: {why}",
                    self.user
                ));
                for call in waiting {
                    self.done(call.id, Err(not_taken()));
                }
            }
        }
    }

    /// A read is made again, as the plugin made it, with the token this
    /// client holds now. Whose token that is, is kept with the read's
    /// number ([`Again`]): what becomes of a refusal of this send goes by
    /// it ([`Driver::read_answered`]).
    fn send_again(&mut self, call: HostCall) {
        let held = self.node.token.get();
        let own = held.is_some() && held == self.renewal.given;
        let how = match own {
            true => Again::OurOwn,
            false => Again::TheFiles,
        };
        self.renewal.again.insert(call.id, how);
        self.host_call(call);
    }

    /// A RENEWAL DID NOT HELP: the node gave this process a token at a
    /// sign-in, and refused for the sign-in the read sent again with it
    /// (`carried`). THE STOP IS SET for the sign-in this session is
    /// ([`Stop`]), whatever token this client holds by now: that this
    /// process's renewal did not help is true of the sign-in. (One that
    /// stands for it already stays as it is.) AND THAT IS THE VERDICT on
    /// this process's own token: "no verdict yet" is over.
    ///
    /// The terminals are led to the sign-in where the refused token is
    /// still the one held: nothing is left to try. Where this client holds
    /// another by now (another terminal's renewal was taken meanwhile),
    /// nobody is led yet: the node may take that one. The next read that
    /// is told under the stop leads ([`Driver::not_taken`]).
    fn did_not_help(&mut self, carried: Option<String>) {
        self.renewal.no_verdict = false;
        if !self.stop_stands() {
            let which = self.own_sign_in();
            self.renewal.stop = Some(Stop { which, led: false });
        }
        if carried == self.node.token.get() {
            self.lead_once();
        }
    }

    /// WHETHER THIS PROCESS MAKES NO SIGN-IN OF ITS OWN: a renewal of its
    /// own did not help ([`Driver::did_not_help`]), and this session is
    /// still the sign-in that was true of. Not for good: a refused read
    /// that is answered on its send again lifts it
    /// ([`Driver::read_answered`]), and a person's new sign-in is another
    /// number. NOT LIFTED BY ANOTHER TOKEN HELD: the stop is for the
    /// sign-in.
    fn stop_stands(&self) -> bool {
        match &self.renewal.stop {
            Some(stop) => stop.which == self.own_sign_in(),
            None => false,
        }
    }

    /// The terminals are led to the sign-in ([`Driver::sign_in_ended`]),
    /// ONCE for the stop that stands: a terminal whose person left the
    /// sign-in screen is not told again at every read.
    fn lead_once(&mut self) {
        match self.renewal.stop.as_mut() {
            Some(stop) if !stop.led => stop.led = true,
            _ => return,
        }
        self.sign_in_ended();
    }

    /// THE NETWORK NO LONGER TAKES THIS SESSION'S SIGN-IN, AND IT CANNOT BE
    /// RENEWED HERE (the key is locked, or the node does not take the
    /// token it gave at a renewal): said to every terminal, and to those
    /// that come. Each says so and brings up its sign-in screen
    /// (`tui.rs`); a command's run, which has no screen, has only the
    /// plugin's failure.
    fn sign_in_ended(&mut self) {
        self.sign_in_was_not_taken = true;
        for terminal in self.terminals.values_mut() {
            terminal.sign_in_not_taken = true;
        }
    }

    /// WHICH SIGN-IN OF THE HOME'S FILE THIS SESSION IS, if it is one of
    /// the home's at all: what was noted when the session began (a process
    /// somebody sits at, a broker process: [`Driver::note_session`]); for a
    /// command's run, which notes nothing, what the file says now. None
    /// where that names another account or another key than this session
    /// acts with (a run on another network than the home's): such a
    /// session's token is kept by this process alone.
    fn own_sign_in(&self) -> Option<WhichSignIn> {
        let which = match &self.session_seen {
            Some((seen, _)) => seen.clone(),
            None => Session::load(&self.home).which_sign_in(),
        };
        self.is_sign_in_of(&which).then_some(which)
    }

    /// Whether `which` names the account and the key this session acts
    /// with: only then is a token of the home's file this session's.
    pub(super) fn is_sign_in_of(&self, which: &WhichSignIn) -> bool {
        !self.user.is_empty()
            && which.user.as_deref() == Some(self.user.as_str())
            && which.key.is_some()
            && which.key == self.key
    }
}

/// THE SIGN-IN ITSELF, as `clpsi login` makes it and as the trial of a
/// session's key does ([`Driver::check_key`]): the node gives a token for
/// a login the account's key signs, through the vault, its signature
/// released by a broker of the user who signs in. The key is unlocked; a
/// key that was locked since is no question to anybody here: the vault
/// refuses, and the sign-in was not made.
fn sign_in_again(
    node: &Node,
    vault: &VaultClient,
    user: AccountNumber,
    account: &str,
    chain: &str,
    key: &str,
) -> Renewed {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => return Renewed::NotMade(format!("{error:#}")),
    };
    let mut broker = Broker::new(account, chain);
    let attempt = runtime.block_on(node.login(user, |transaction, sign_for, stored| {
        let signing = vault.prepare(key, transaction, sign_for, stored)?;
        let call = broker
            .sign_in(signing.signed_hash.to_vec())
            .map_err(|why| anyhow!("{why}"))?;
        Ok(VaultClient::assemble(
            signing.packed,
            vault.sign_digest(key, &call.digest)?,
        ))
    }));
    match attempt {
        Ok(token) => Renewed::Token(token),
        Err(error) => {
            // Only a refusal of the sign-in itself says the key is not the
            // account's; a node that cannot be reached says nothing.
            let why = format!("{error:#}");
            match why.contains(crate::node::KEY_REFUSED) {
                true => Renewed::Refused,
                false => Renewed::NotMade(why),
            }
        }
    }
}

/// THE NEW TOKEN IS KEPT IN THE HOME'S SESSION FILE, where the file still
/// says the session it was made for (`which`: the same network, account,
/// key and number of the sign-in). The token is written and nothing else
/// of the file changes: THE NUMBER STAYS, for a renewal is no person's
/// sign-in. The home's other terminals take the token at their next look
/// ([`Driver::look_at_session`]), and none of them ends for it.
///
/// Where the file says another session by now (somebody signed out, or in
/// again, meanwhile), or this session is none of the home's (`which` is
/// none), nothing is written: the token is this process's alone.
///
/// TWO TERMINALS THAT RENEW AT THE SAME MOMENT each write their token: the
/// later write stands, and the other takes it at its next look.
///
/// THE LIMIT, accepted: the file is read and then written. A person's
/// sign-in that another process writes in the instant between is written
/// over by this. The token written is this session's own, of an account
/// this home's person held: nothing is gained by anyone. The person who
/// signed in finds at the next look that the home says another session.
fn kept(home: &Home, which: Option<&WhichSignIn>, token: &str) {
    let mut session = Session::load(home);
    if which != Some(&session.which_sign_in()) {
        crate::dev_log(
            "the renewed token is not written: the home's session file says another session",
        );
        return;
    }
    session.token = Some(token.to_string());
    if let Err(error) = session.save(home) {
        crate::dev_log(&format!(
            "the renewed token could not be written to the home's session file: {error:#}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checker::tests::{is_record_asked, record_answer};
    use crate::checkers::tests::{checkers_answer, the_standard_checkers, CHECKERS_LINE};
    use crate::driver::tests::{
        a_driver, a_driver_at, alice_can_sign, asks_host, has_a_locked_key, the_users_record,
        OwnHome,
    };
    use crate::node::tests::{
        a_signing_head, head_answer, node_holding_back, FarEnd, HeldBack, HEAD_LINE, HELD_BACK,
    };
    use crate::views::tests::Fake;
    use psibase_client_plugin::envelope::ERROR;
    use psibase_client_plugin::host;
    use psibase_client_plugin::stamp::Stamped;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// The token alice's session began with. The node of these tests no
    /// longer takes it.
    const OLD: &str = "alices-session";
    /// What the node answers a read that carries a token it takes.
    const ANSWER: &[u8] = br#"{"data":{"thread":{"id":7}}}"#;
    /// A sign-in, and a read of shop (text: shop publishes no pql schema),
    /// as the node gets them.
    const LOGIN_LINE: &str = "POST /login HTTP/1.1";
    const READ_LINE: &str = "POST /graphql HTTP/1.1";
    /// What a plugin is told where the network no longer takes the sign-in
    /// and it was not renewed; and where the node refused the sign-in.
    const NOT_TAKEN: &str = "not-signed-in: the network no longer takes this sign-in";
    const REPLACED: &str = "key-replaced: this account's key was replaced; sign in again";

    /// Every request line a test's node got.
    type Lines = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    /// How often a test's node got the request `line`.
    fn count(lines: &Lines, line: &str) -> usize {
        lines
            .lock()
            .unwrap()
            .iter()
            .filter(|got| *got == line)
            .count()
    }

    /// How the node of a test answers a sign-in.
    #[derive(Clone, Copy)]
    enum SignIn {
        /// The n-th with the token `alices-renewed-n`.
        Gives,
        /// In the words that say the key is not the account's.
        Refuses,
        /// With a failure that says nothing of the key.
        Fails,
    }

    /// What every token begins with that the node of a test gives at a
    /// sign-in ([`SignIn::Gives`]).
    const GIVEN: &str = "alices-renewed-";

    /// WHICH TOKENS THE NODE OF A TEST TAKES for a read: those that begin
    /// with one of the names the test gave. The test may give other names
    /// later: a token's time ends, another terminal's is taken. And what
    /// happens elsewhere at each read the node gets, where the test says
    /// so ([`Takes::at_each_read`]). And what the node does with its NEXT
    /// reads whatever they carry, where the test says so
    /// ([`Takes::the_next_reads_go`]).
    #[derive(Clone)]
    struct Takes(
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        Elsewhere,
        Said,
    );

    /// What a test has happen elsewhere at each read its node gets.
    type Elsewhere = std::sync::Arc<std::sync::Mutex<Option<Box<dyn FnMut() + Send>>>>;

    /// What a test said of its node's next reads, in the order the node
    /// gets them.
    type Said = std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<Then>>>;

    /// What the node of a test does with a read, whatever token it
    /// carries, where the test said so ([`Takes::the_next_reads_go`]).
    #[derive(Clone, Copy)]
    enum Then {
        /// 401, "sign-in required": as a read whose token it does not take.
        Refused,
        /// [`ANSWER`]: as a read whose token it takes.
        Answered,
        /// 503: a failure of the node's own, which says nothing of the token.
        Fails,
        /// Nothing, until the test says ([`the_read_held_back`], [`let_go`]).
        Held,
    }

    /// What the node of a test answers a read: as one whose token it takes
    /// (`taken`), or 401.
    fn a_reads_answer(taken: bool) -> (&'static str, String, Vec<u8>) {
        match taken {
            true => ("200 OK", String::new(), ANSWER.to_vec()),
            false => (
                "401 Unauthorized",
                String::new(),
                b"sign-in required".to_vec(),
            ),
        }
    }

    impl Takes {
        fn of(tokens: &[&str]) -> Takes {
            let takes = Takes(Default::default(), Default::default(), Default::default());
            takes.now(tokens);
            takes
        }

        /// THE NEXT READS THE NODE GETS, in the order it gets them, go as
        /// `said`, whatever token each carries; the reads after them by the
        /// token again.
        fn the_next_reads_go(&self, said: &[Then]) {
            *self.2.lock().unwrap() = said.iter().copied().collect();
        }

        /// What the test said of the read the node got just now, if it said.
        fn said_of_this_read(&self) -> Option<Then> {
            self.2.lock().unwrap().pop_front()
        }

        /// From now on: the tokens that begin with one of `tokens`, and no other.
        fn now(&self, tokens: &[&str]) {
            *self.0.lock().unwrap() = tokens.iter().map(|token| token.to_string()).collect();
        }

        /// From now on, AT EACH READ THE NODE GETS and before it answers,
        /// `happens`: another terminal of the home is at work meanwhile.
        fn at_each_read(&self, happens: impl FnMut() + Send + 'static) {
            *self.1.lock().unwrap() = Some(Box::new(happens));
        }

        /// The node got a read: what the test said happens elsewhere then.
        fn a_read_came(&self) {
            if let Some(happens) = self.1.lock().unwrap().as_mut() {
                happens();
            }
        }

        /// Whether `request` carries a token the node takes now.
        fn the_token_of(&self, request: &[u8]) -> bool {
            let request = String::from_utf8_lossy(request).to_ascii_lowercase();
            self.0
                .lock()
                .unwrap()
                .iter()
                .any(|token| request.contains(&format!("authorization: bearer {token}")))
        }
    }

    /// A NODE THAT NO LONGER TAKES THE TOKEN ALICE'S SESSION BEGAN WITH.
    /// A read of shop it answers 401, "sign-in required", unless the read
    /// carries a token the node takes (`takes`: the test says which, and
    /// may say otherwise later): then [`ANSWER`]. A sign-in it answers as
    /// `sign_in` says. A signer is given the head, alice's record
    /// (`record`) and the network's key checkers. Anything else: 404 (an
    /// app's file among it: the node has none). It has an event socket:
    /// the test has the node's end of each one opened ([`Played`]). And it
    /// holds a read's answer back where the test said so ([`Then::Held`]):
    /// the test has each such read as the node holds it.
    async fn a_node_that_no_longer_takes_the_token(
        record: Vec<u8>,
        sign_in: SignIn,
        takes: Takes,
    ) -> (Node, Played) {
        let given = AtomicUsize::new(0);
        let (sockets, came) = tokio::sync::mpsc::unbounded_channel();
        let (holds, held) = tokio::sync::mpsc::unbounded_channel();
        let play = move |line: &str, request: &[u8]| {
            if line == HEAD_LINE {
                head_answer(&a_signing_head())
            } else if line == CHECKERS_LINE {
                checkers_answer(&the_standard_checkers())
            } else if is_record_asked(line, request) {
                record_answer(record.clone())
            } else if line == LOGIN_LINE {
                match sign_in {
                    SignIn::Gives => {
                        let n = given.fetch_add(1, Ordering::SeqCst) + 1;
                        (
                            "200 OK",
                            "Content-Type: application/json\r\n".to_string(),
                            format!(r#"{{"access_token":"{GIVEN}{n}","token_type":"bearer"}}"#)
                                .into_bytes(),
                        )
                    }
                    SignIn::Refuses => (
                        "500 Internal Server Error",
                        String::new(),
                        b"Login failed".to_vec(),
                    ),
                    SignIn::Fails => (
                        "503 Service Unavailable",
                        String::new(),
                        b"the node is stopping".to_vec(),
                    ),
                }
            } else if line == READ_LINE {
                takes.a_read_came();
                match takes.said_of_this_read() {
                    Some(Then::Held) => (HELD_BACK, String::new(), Vec::new()),
                    Some(Then::Fails) => (
                        "503 Service Unavailable",
                        String::new(),
                        b"the node is stopping".to_vec(),
                    ),
                    Some(Then::Answered) => a_reads_answer(true),
                    Some(Then::Refused) => a_reads_answer(false),
                    None => a_reads_answer(takes.the_token_of(request)),
                }
            } else {
                ("404 Not Found", String::new(), Vec::new())
            }
        };
        let (node, lines, requests) = node_holding_back(play, Some(sockets), Some(holds)).await;
        let played = Played {
            lines,
            requests,
            sockets: came,
            held,
        };
        (node, played)
    }

    /// What a test has of its node, beside the client its driver holds:
    /// every request line the node got; every request whole, in the order
    /// they came; the node's end of each event socket a client opened
    /// there, as they come; and each read whose answer the node holds
    /// back, as they come.
    struct Played {
        lines: Lines,
        requests: std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
        sockets: tokio::sync::mpsc::UnboundedReceiver<FarEnd>,
        held: tokio::sync::mpsc::UnboundedReceiver<HeldBack>,
    }

    /// THE DRIVER RUNS UNTIL THE NODE HOLDS A READ'S ANSWER BACK: that
    /// read, as the node holds it, and the token it carried. None: the
    /// node came to hold none.
    async fn the_read_held_back(
        driver: &mut Driver,
        played: &mut Played,
    ) -> Option<(HeldBack, Option<String>)> {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            if let Ok(held) = played.held.try_recv() {
                let carried = the_token_sent(&held.request);
                return Some((held, carried));
            }
            if Instant::now() >= end {
                return None;
            }
            driver.step(Duration::from_millis(50)).await;
        }
    }

    /// The token the node's held read carried. None: the node holds none,
    /// or the read carried none.
    fn carried_by(held: &Option<(HeldBack, Option<String>)>) -> Option<&str> {
        held.as_ref().and_then(|(_, carried)| carried.as_deref())
    }

    /// THE NODE ANSWERS A READ IT HELD BACK: as one whose token it takes
    /// (`taken`), or 401. (Where the node came to hold none, nothing.)
    async fn let_go(held: Option<(HeldBack, Option<String>)>, taken: bool) {
        if let Some((held, _)) = held {
            held.answered(a_reads_answer(taken)).await
        }
    }

    /// The tokens the reads carried, in the order the node got them.
    fn the_tokens_reads_went_with(played: &Played) -> Vec<Option<String>> {
        let requests = played.requests.lock().unwrap();
        requests
            .iter()
            .filter(|request| the_line_of(request) == READ_LINE)
            .map(|request| the_token_sent(request))
            .collect()
    }

    /// THE HOME'S SESSION FILE SAYS ALICE, signed in on the tests' network
    /// with her key `alice`: by the sign-in `number`, with `token`.
    /// Written as every writer writes it ([`Session::save`]).
    fn the_home_says(home: &OwnHome, token: &str, number: u64) {
        the_home_at_says(&home.0, token, number)
    }

    /// The same of the home in the directory `dir`.
    fn the_home_at_says(dir: &std::path::Path, token: &str, number: u64) {
        Session {
            api: Some("http://psibase.localhost:1/".to_string()),
            chain: Some("c0ffee".to_string()),
            user: Some("alice".to_string()),
            token: Some(token.to_string()),
            key: Some("alice".to_string()),
            sign_in: Some(number),
            ..Session::default()
        }
        .save(&Home(dir.to_path_buf()))
        .unwrap();
    }

    /// ALICE'S SESSION, as a process somebody sits at has it, on a node
    /// that no longer takes its token: the home's file says alice, by her
    /// sign-in 4, with the token [`OLD`]; the driver noted that, and its
    /// node client holds the token; her key `alice` is in a vault of the
    /// test's own, open (`locked`: locked). With shop's plugin. `takes`:
    /// the node takes the tokens it gives at a sign-in, for good.
    async fn alices_session(
        name: &str,
        locked: bool,
        sign_in: SignIn,
        takes: bool,
    ) -> (Driver, Fake, OwnHome, Lines) {
        let given: &[&str] = if takes { &[GIVEN] } else { &[] };
        a_session(name, locked, sign_in, &Takes::of(given), true).await
    }

    /// As [`alices_session`], on a node that takes the tokens `takes`
    /// names, which the test may change. `noted`: the driver noted the
    /// home's session, as a process somebody sits at does; a command's run
    /// notes nothing.
    async fn a_session(
        name: &str,
        locked: bool,
        sign_in: SignIn,
        takes: &Takes,
        noted: bool,
    ) -> (Driver, Fake, OwnHome, Lines) {
        let (driver, plugin, home, played) =
            a_session_at_its_node(name, locked, sign_in, takes, noted).await;
        (driver, plugin, home, played.lines)
    }

    /// As [`a_session`], with all the test has of the node ([`Played`]).
    /// The driver's client is turned to the test's node AND KEEPS THE
    /// HOLDER OF THE TOKEN the driver was made with: whatever was given
    /// that holder when the driver was made goes on reading it. (The apps'
    /// own way to the node still names no node that is there: a test that
    /// has an app's file asked for says where: [`apps_reach_the_node`].)
    async fn a_session_at_its_node(
        name: &str,
        locked: bool,
        sign_in: SignIn,
        takes: &Takes,
        noted: bool,
    ) -> (Driver, Fake, OwnHome, Played) {
        // (A home of this test's own, named apart from every other test's.)
        let (mut driver, plugin, home) = a_driver(&format!("renewal-{name}"), false);
        match locked {
            true => has_a_locked_key(&mut driver, &home),
            false => alice_can_sign(&mut driver, &home),
        }
        let record = the_users_record(&driver);
        let (mut node, played) =
            a_node_that_no_longer_takes_the_token(record, sign_in, takes.clone()).await;
        node.token = driver.node.token.clone();
        node.token.set(Some(OLD.to_string()));
        driver.node = node;
        the_home_says(&home, OLD, 4);
        if noted {
            driver.note_session();
        }
        (driver, plugin, home, played)
    }

    /// THE APPS' OWN WAY TO THE NODE names the test's node: the address,
    /// and nothing else of it is touched. Which token goes that way is what
    /// the driver was made to give it.
    fn apps_reach_the_node(driver: &mut Driver) {
        driver.apps.node.api = driver.node.api.to_string();
    }

    /// The token a request carried, as the node got it. None: it carried none.
    fn the_token_sent(request: &[u8]) -> Option<String> {
        const NAMED: &str = "authorization: bearer ";
        String::from_utf8_lossy(request).lines().find_map(|line| {
            line.to_ascii_lowercase()
                .starts_with(NAMED)
                .then(|| line[NAMED.len()..].to_string())
        })
    }

    /// The request line of a request, as the node got it.
    fn the_line_of(request: &[u8]) -> String {
        String::from_utf8_lossy(request)
            .lines()
            .next()
            .unwrap_or_default()
            .to_string()
    }

    /// How an app's plugin file is asked of its site.
    const FILE_LINE: &str = "GET /client/client-plugin.wasm HTTP/1.1";

    /// The tokens the requests for an app's plugin file carried, in the
    /// order the node got them.
    fn the_tokens_files_were_asked_with(played: &Played) -> Vec<Option<String>> {
        let requests = played.requests.lock().unwrap();
        requests
            .iter()
            .filter(|request| the_line_of(request) == FILE_LINE)
            .map(|request| the_token_sent(request))
            .collect()
    }

    /// THE DRIVER'S OWN LOOK AT WHAT RUNS asks shop's site for its plugin
    /// file once more (shop's plugin runs, as far as the look knows: it was
    /// started from the site): the driver runs until the node got that
    /// request and the look has ended, and no further look is made after.
    /// The token the request carried; Err: none came.
    async fn an_apps_file_is_asked_for(
        driver: &mut Driver,
        played: &Played,
    ) -> std::result::Result<Option<String>, String> {
        let running = crate::apps::Running {
            hash: [0; 32],
            etag: None,
        };
        let shops = ("shop".to_string(), crate::apps::PLUGIN_FILE.to_string());
        driver.apps.running.lock().unwrap().insert(shops, running);
        let before = the_tokens_files_were_asked_with(played).len();
        let end = Instant::now() + Duration::from_secs(60);
        driver.module_check = Duration::ZERO;
        while the_tokens_files_were_asked_with(played).len() == before && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        driver.module_check = Duration::from_secs(3600);
        while driver.checking_modules && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        the_tokens_files_were_asked_with(played)
            .get(before)
            .cloned()
            .ok_or("no file was asked for".to_string())
    }

    /// THE NEXT EVENT SOCKET A CLIENT OPENS AT THE NODE, and the token its
    /// first message names (the hello: who is asking). The node's end is
    /// handed back: the connection lives until the test drops it. Err: no
    /// socket came, or no such message on it.
    async fn the_next_hello(
        played: &mut Played,
    ) -> (std::result::Result<Option<String>, String>, Option<FarEnd>) {
        use futures_util::StreamExt;
        let within = Duration::from_secs(60);
        let Ok(Some(mut socket)) = tokio::time::timeout(within, played.sockets.recv()).await else {
            return (Err("no event socket was opened".to_string()), None);
        };
        let hello = match tokio::time::timeout(within, socket.next()).await {
            Ok(Some(Ok(message))) => crate::events::tests::the_token_of(&message.into_data()),
            _ => Err("no hello came on the event socket".to_string()),
        };
        (hello, Some(socket))
    }

    /// A query in GraphQL text, as a plugin gives the host one.
    fn a_query() -> host::Query {
        host::Query {
            content_type: host::GRAPHQL.to_string(),
            body: b"{ thread(id: 7) { id } }".to_vec(),
        }
    }

    /// Shop's plugin reads its own service by the host's `method`, as its
    /// request `number`.
    fn reads(driver: &mut Driver, plugin: &Fake, number: u64, method: &str) {
        match method {
            "read_at" => asks_host(
                driver,
                plugin,
                "shop",
                None,
                number,
                method,
                &(a_query(), 0u32),
            ),
            _ => asks_host(driver, plugin, "shop", None, number, method, &(a_query(),)),
        }
    }

    /// The driver runs until the plugin's request `number` is answered:
    /// the answer's bytes, or the failure's text whole.
    async fn answered(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
    ) -> std::result::Result<Vec<u8>, String> {
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(number).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        the_answer(plugin, number)
    }

    /// What the plugin's request `number` was answered, as it stands now.
    fn the_answer(plugin: &Fake, number: u64) -> std::result::Result<Vec<u8>, String> {
        match plugin.replies(number).pop() {
            Some((how, said)) if how == ERROR => {
                Err(psio::from_pssz::<String>(&said).unwrap_or_default())
            }
            Some((_, said)) => Ok(said),
            None => Err("no answer".to_string()),
        }
    }

    /// As [`answered`], for a test that holds how often a read may go out:
    /// the driver runs until the plugin's request `number` is answered, OR
    /// UNTIL THE NODE GOT MORE sign-ins or more reads than `most` allows
    /// (sign-ins, reads): then it ends at once with "past the bound",
    /// whatever would still come.
    async fn answered_within(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        lines: &Lines,
        most: (usize, usize),
    ) -> std::result::Result<Vec<u8>, String> {
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(number).is_empty() && Instant::now() < end {
            if count(lines, LOGIN_LINE) > most.0 || count(lines, READ_LINE) > most.1 {
                return Err("past the bound".to_string());
            }
            driver.step(Duration::from_millis(50)).await;
        }
        the_answer(plugin, number)
    }

    /// What the terminal 0 was led to: whether its person is asked a
    /// question, whether it was told that the key was replaced, and
    /// whether it was told that the network no longer takes the sign-in.
    fn led_to(driver: &Driver) -> (bool, bool, bool) {
        (
            driver.question(0).is_some(),
            driver.term(0).key_replaced,
            driver.term(0).sign_in_not_taken,
        )
    }

    /// RENEWED ONCE, AND THE READ ANSWERED. The node answers the read 401;
    /// alice's key is open. The host signs in again, once, sends the read
    /// again with the token the node gave, and the plugin has the answer,
    /// by each of the three calls it reads its own service with (the two
    /// later ones go with the new token and are answered at once). The
    /// node client holds the new token; the home's session file has it,
    /// AND THE NUMBER OF THE SIGN-IN IT HAD; nobody is asked anything and
    /// no terminal is led anywhere. THE FAULT: the plugin told
    /// `not-signed-in` (no renewal); a renewal that takes a new number.
    #[tokio::test]
    async fn a_read_refused_for_the_sign_in_is_answered_after_one_quiet_renewal() {
        let (mut driver, plugin, home, lines) =
            alices_session("renewed", false, SignIn::Gives, true).await;
        let mut answers = Vec::new();
        for (number, method) in [(1, "query"), (2, "read"), (3, "read_at")] {
            reads(&mut driver, &plugin, number, method);
            answers.push(answered(&mut driver, &plugin, number).await);
        }
        let stamped = psio::to_pssz(&Stamped {
            body: ANSWER.to_vec(),
            block: None,
        });
        let file = Session::load(&Home(home.0.clone()));
        let renewed = Some("alices-renewed-1".to_string());
        assert_eq!(
            (
                answers,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
                driver.node.token.get(),
                file.token,
                file.sign_in,
                led_to(&driver)
            ),
            (
                vec![
                    Ok(psio::to_pssz(&ANSWER.to_vec())),
                    Ok(stamped.clone()),
                    Ok(stamped)
                ],
                1,
                4,
                renewed.clone(),
                renewed,
                Some(4),
                (false, false, false)
            )
        );
    }

    /// NOT TWICE. The node gives a token at the sign-in and answers the
    /// read 401 again with it. The read was sent again once: the plugin is
    /// told that the network no longer takes the sign-in, no second
    /// sign-in is made for that read, and the terminal is told that the
    /// sign-in is not taken (which brings up its sign-in screen). THE
    /// FAULT: a read that is renewed for and sent again as often as it is
    /// refused; a terminal left saying that it is signed in.
    #[tokio::test]
    async fn a_read_refused_again_after_the_renewal_is_told_and_not_renewed_for_twice() {
        let (mut driver, plugin, _home, lines) =
            alices_session("not-twice", false, SignIn::Gives, false).await;
        reads(&mut driver, &plugin, 1, "query");
        let told = answered_within(&mut driver, &plugin, 1, &lines, (1, 2)).await;
        assert_eq!(
            (
                told,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
                led_to(&driver)
            ),
            (Err(NOT_TAKEN.to_string()), 1, 2, (false, false, true))
        );
    }

    /// A RENEWAL THAT DID NOT HELP ENDS IN THE SIGN-IN, AND IS NOT MADE
    /// AGAIN. The node gives a token at the sign-in and does not take it:
    /// the read sent again with it is refused as the first was. The plugin
    /// is told that the network no longer takes the sign-in, the terminal
    /// is told so, AND THE NEXT REFUSED READ IS TOLD AT ONCE: it goes out
    /// once, and no second sign-in is made. THE FAULT: a node that keeps a
    /// terminal signing, once for each read a plugin makes.
    #[tokio::test]
    async fn after_a_renewal_that_did_not_help_the_next_refused_read_is_told_and_nothing_is_signed()
    {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, lines) =
            a_session("no-help", false, SignIn::Gives, &takes, true).await;
        let mut found = Vec::new();
        for (number, most) in [(1, (1, 2)), (2, (1, 3))] {
            reads(&mut driver, &plugin, number, "query");
            let told = answered_within(&mut driver, &plugin, number, &lines, most).await;
            found.push((
                told,
                led_to(&driver),
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
            ));
        }
        let (told, led) = (Err(NOT_TAKEN.to_string()), (false, false, true));
        assert_eq!(found, [(told.clone(), led, 1, 2), (told, led, 1, 3)]);
    }

    /// A REFUSED READ THAT IS ANSWERED ON ITS SEND AGAIN LIFTS THE STOP:
    /// the node takes a token again. After a renewal that did not help,
    /// another terminal of the home renews the sign-in and the node takes
    /// its token: this session's next refused read is sent again with it,
    /// once, and answered, with no sign-in of this process's. And when
    /// that token's time is over, the next refused read IS renewed for and
    /// answered: the stop was lifted, it did not stand for good. THE
    /// FAULT: a session that never renews again once one renewal did not
    /// help.
    #[tokio::test]
    async fn another_terminals_renewal_lifts_what_a_renewal_that_did_not_help_stopped() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, home, lines) =
            a_session("no-help-elsewhere", false, SignIn::Gives, &takes, true).await;
        reads(&mut driver, &plugin, 1, "query");
        let stopped = answered_within(&mut driver, &plugin, 1, &lines, (1, 2)).await;
        // Another terminal of the home renewed the sign-in (the number it
        // had), and the node takes its token.
        the_home_says(&home, "another-terminals", 4);
        takes.now(&["another-terminals"]);
        reads(&mut driver, &plugin, 2, "query");
        let with_the_others = (
            answered_within(&mut driver, &plugin, 2, &lines, (1, 4)).await,
            count(&lines, LOGIN_LINE),
        );
        // That token's time is over; the node takes what it gives from now on.
        takes.now(&[GIVEN]);
        reads(&mut driver, &plugin, 3, "query");
        let renewed = (
            answered_within(&mut driver, &plugin, 3, &lines, (2, 6)).await,
            count(&lines, LOGIN_LINE),
        );
        let answer = psio::to_pssz(&ANSWER.to_vec());
        assert_eq!(
            (stopped, with_the_others, renewed),
            (
                Err(NOT_TAKEN.to_string()),
                (Ok(answer.clone()), 1),
                (Ok(answer), 2)
            )
        );
    }

    /// A PERSON'S NEW SIGN-IN IS RENEWED FOR AGAIN. A command's run notes
    /// nothing of the home's session: which sign-in it is, it reads from
    /// the home's file at each refusal. After a renewal that did not help,
    /// its next refused read is told at once, with no sign-in. Then a
    /// person signs in again on the home, as alice with her key: the file
    /// has the next number. The next refused read makes a sign-in again
    /// and is answered: what stopped the renewals held for THAT sign-in.
    /// THE FAULT: renewals stopped for the account, or for as long as the
    /// process lives.
    #[tokio::test]
    async fn a_persons_new_sign_in_is_renewed_for_again_after_a_renewal_that_did_not_help() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, home, lines) =
            a_session("no-help-a-person", false, SignIn::Gives, &takes, false).await;
        let mut stopped = Vec::new();
        for (number, most) in [(1, (1, 2)), (2, (1, 3))] {
            reads(&mut driver, &plugin, number, "query");
            stopped.push((
                answered_within(&mut driver, &plugin, number, &lines, most).await,
                count(&lines, LOGIN_LINE),
            ));
        }
        let next = Session::next_sign_in(&Home(home.0.clone()));
        the_home_says(&home, "a-persons-new", next);
        // (The node takes the token of its second sign-in, and no other.)
        takes.now(&["alices-renewed-2"]);
        reads(&mut driver, &plugin, 3, "query");
        let renewed = (
            answered_within(&mut driver, &plugin, 3, &lines, (2, 5)).await,
            count(&lines, LOGIN_LINE),
        );
        let told = Err(NOT_TAKEN.to_string());
        assert_eq!(
            (stopped, renewed),
            (
                vec![(told.clone(), 1), (told, 1)],
                (Ok(psio::to_pssz(&ANSWER.to_vec())), 2)
            )
        );
    }

    /// A TOKEN TAKEN FROM THE HOME'S FILE THAT THE NODE DOES NOT TAKE
    /// EITHER IS NO END: this process has signed nothing yet. Another
    /// terminal renewed the sign-in a while ago, and its token's time is
    /// over too. The read goes out with the token it had (refused), again
    /// with the file's (refused); THEN THIS PROCESS SIGNS IN, ONCE, and the
    /// read goes out a third time and is answered. Nobody is led anywhere,
    /// and this client holds the token its sign-in was given. THE FAULT:
    /// the plugin told `not-signed-in` for what one sign-in mends (a
    /// plugin does not poll: its app would stand in that failure).
    #[tokio::test]
    async fn a_read_refused_with_the_files_token_is_renewed_for_by_one_sign_in_and_answered() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, home, lines) =
            a_session("the-files-token", false, SignIn::Gives, &takes, true).await;
        the_home_says(&home, "another-terminals", 4);
        reads(&mut driver, &plugin, 1, "query");
        let answer = answered_within(&mut driver, &plugin, 1, &lines, (1, 3)).await;
        assert_eq!(
            (
                answer,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
                led_to(&driver),
                driver.node.token.get().as_deref()
            ),
            (
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                1,
                3,
                (false, false, false),
                Some("alices-renewed-1")
            )
        );
    }

    /// AT MOST THREE TIMES, AND ONE SIGN-IN. The node takes no token at
    /// all: not the one the read had, not the one in the home's file
    /// (another terminal's), not the one it gives this process. The read
    /// goes out three times and no more, and this process signs in once
    /// and no more; the plugin is told, the terminal is told that the
    /// sign-in is not taken, and the next refused read goes out once and
    /// is told, with nothing signed. THE FAULT: a fourth send, or a second
    /// sign-in, for one read.
    #[tokio::test]
    async fn one_read_goes_out_three_times_at_most_and_is_signed_in_for_once() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, home, lines) =
            a_session("three-times", false, SignIn::Gives, &takes, true).await;
        the_home_says(&home, "another-terminals", 4);
        let mut found = Vec::new();
        for (number, most) in [(1, (1, 3)), (2, (1, 4))] {
            reads(&mut driver, &plugin, number, "query");
            let told = answered_within(&mut driver, &plugin, number, &lines, most).await;
            found.push((
                told,
                led_to(&driver),
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
            ));
        }
        let (told, led) = (Err(NOT_TAKEN.to_string()), (false, false, true));
        assert_eq!(found, [(told.clone(), led, 1, 3), (told, led, 1, 4)]);
    }

    /// A REFUSED SIGN-IN LEADS TO THE SIGN-IN SCREEN. The node answers the
    /// renewal's sign-in "Login failed": the key is not the account's any
    /// more. The plugin is told that the key was replaced, the terminal is
    /// told so (which brings up its sign-in screen), the read is not sent
    /// again, and the token this client holds and the one in the home's
    /// file are as they were. THE FAULT: the plugin told `not-signed-in`
    /// and no terminal led anywhere.
    #[tokio::test]
    async fn a_renewal_the_node_refuses_tells_that_the_key_was_replaced_and_leads_to_the_sign_in() {
        let (mut driver, plugin, home, lines) =
            alices_session("refused", false, SignIn::Refuses, true).await;
        reads(&mut driver, &plugin, 1, "query");
        let told = answered(&mut driver, &plugin, 1).await;
        let old = Some(OLD.to_string());
        assert_eq!(
            (
                told,
                led_to(&driver),
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
                driver.node.token.get(),
                Session::load(&Home(home.0.clone())).token
            ),
            (
                Err(REPLACED.to_string()),
                (false, true, false),
                1,
                1,
                old.clone(),
                old
            )
        );
    }

    /// A LOCKED KEY SIGNS NOTHING, AND NOBODY IS ASKED FOR IT. The node
    /// answers the read 401 and alice's key is locked. The plugin is told
    /// that the network no longer takes the sign-in; the terminal is told
    /// so (which brings up its sign-in screen); its person is asked no
    /// question; the key is still locked; and the node was asked nothing
    /// a signing begins with (no head) and for no sign-in. THE FAULT: the
    /// key's passphrase asked for; no terminal led to the sign-in.
    #[tokio::test]
    async fn with_a_locked_key_nothing_is_signed_nobody_is_asked_and_the_terminal_leads_to_the_sign_in(
    ) {
        let (mut driver, plugin, _home, lines) =
            alices_session("locked", true, SignIn::Gives, true).await;
        reads(&mut driver, &plugin, 1, "query");
        let told = answered(&mut driver, &plugin, 1).await;
        assert_eq!(
            (
                told,
                led_to(&driver),
                driver.vault.is_unlocked("alice"),
                count(&lines, HEAD_LINE),
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE)
            ),
            (
                Err(NOT_TAKEN.to_string()),
                (false, false, true),
                false,
                0,
                0,
                1
            )
        );
    }

    /// A SIGN-IN THAT COULD NOT BE MADE says nothing of the key. The node
    /// answers the renewal's sign-in with a failure of its own (503). The
    /// plugin is told that the network no longer takes the sign-in, no
    /// terminal is led anywhere, the token is as it was, AND THE NEXT
    /// REFUSED READ TRIES AGAIN (a second sign-in is asked for). THE
    /// FAULT: taken for a replaced key; or remembered, so that nothing is
    /// tried again.
    #[tokio::test]
    async fn a_renewal_that_could_not_be_made_is_told_as_not_signed_in_and_tried_again_at_the_next_read(
    ) {
        let (mut driver, plugin, _home, lines) =
            alices_session("not-made", false, SignIn::Fails, true).await;
        let mut told = Vec::new();
        for number in [1, 2] {
            reads(&mut driver, &plugin, number, "query");
            told.push(answered(&mut driver, &plugin, number).await);
        }
        assert_eq!(
            (
                told,
                led_to(&driver),
                count(&lines, LOGIN_LINE),
                driver.node.token.get().as_deref()
            ),
            (
                vec![Err(NOT_TAKEN.to_string()), Err(NOT_TAKEN.to_string())],
                (false, false, false),
                2,
                Some(OLD)
            )
        );
    }

    /// ONE SIGN-IN FOR ALL THE READS IT IS NEEDED FOR. Three reads go out
    /// with the token the node no longer takes, and all three are refused.
    /// The host signs in ONCE between them; each is sent again once, and
    /// each is answered. THE FAULT: a sign-in for each refused read.
    #[tokio::test]
    async fn reads_refused_together_are_renewed_for_by_one_sign_in_between_them() {
        let (mut driver, plugin, _home, lines) =
            alices_session("one-sign-in", false, SignIn::Gives, true).await;
        for number in [1, 2, 3] {
            reads(&mut driver, &plugin, number, "query");
        }
        let mut answers = Vec::new();
        for number in [1, 2, 3] {
            answers.push(answered(&mut driver, &plugin, number).await);
        }
        let answer = psio::to_pssz(&ANSWER.to_vec());
        assert_eq!(
            (answers, count(&lines, LOGIN_LINE), count(&lines, READ_LINE)),
            (
                vec![Ok(answer.clone()), Ok(answer.clone()), Ok(answer)],
                1,
                6
            )
        );
    }

    /// A driver for alice that noted the home's session: alice, by her
    /// sign-in 4, with the token [`OLD`], which its node client holds; it
    /// acts with her key `alice`. No node is reached and no vault asked.
    fn a_noted_session(name: &str) -> (Driver, OwnHome) {
        let (mut driver, _plugin, home) = a_driver(&format!("renewal-{name}"), false);
        driver.key = Some("alice".to_string());
        driver.node.token.set(Some(OLD.to_string()));
        the_home_says(&home, OLD, 4);
        driver.note_session();
        (driver, home)
    }

    /// ANOTHER TERMINAL'S RENEWAL DOES NOT END THIS SESSION. Another
    /// process of the home renewed the sign-in: the home's file has
    /// another token and the number it had. A look finds no change of
    /// session, tells the terminals nothing, AND TAKES THE TOKEN: this
    /// client's next request goes with it. THE FAULT: "alice signed in
    /// again on this home (in another terminal)", and the session over;
    /// or the session kept with the token the node no longer takes.
    #[test]
    fn another_terminals_renewal_is_taken_quietly_and_does_not_end_this_session() {
        let (mut driver, home) = a_noted_session("renewed-elsewhere");
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        assert_eq!(
            (
                over,
                driver.session_moved(),
                driver.node.token.get().as_deref()
            ),
            (false, None, Some("another-terminals"))
        );
    }

    /// A PERSON'S NEW SIGN-IN STILL ENDS THIS SESSION. A person signed in
    /// again on the home, as the same account with the same key: the file
    /// has the next number ([`Session::next_sign_in`]), which is what says
    /// so: with another token, and (so that nothing but the number tells)
    /// with the very token it had. A look finds the session over each
    /// time, says so in the words it always had, and this client keeps
    /// the token it held. THE FAULT: a sign-in told from a renewal by the
    /// token, or not at all.
    #[test]
    fn a_persons_new_sign_in_ends_this_session_whatever_its_token() {
        let mut found = Vec::new();
        for (name, token) in [("signed-in-again", "a-persons-new"), ("same-token", OLD)] {
            let (mut driver, home) = a_noted_session(name);
            let next = Session::next_sign_in(&Home(home.0.clone()));
            the_home_says(&home, token, next);
            found.push((
                driver.look_at_session(),
                driver.session_moved(),
                driver.node.token.get(),
            ));
        }
        let said = Some((
            "alice signed in again on this home (in another terminal)".to_string(),
            "as alice".to_string(),
        ));
        let old = Some(OLD.to_string());
        assert_eq!(
            found,
            [(true, said.clone(), old.clone()), (true, said, old)]
        );
    }

    /// A RENEWAL THAT DID NOT HELP STOPS, WHATEVER TOKEN THIS CLIENT HOLDS
    /// BY THEN. While the read sent again with this process's own token is
    /// under way, another terminal of the home renews the sign-in, and
    /// this one takes its token at a look (as at a key's press). The read
    /// is refused: this process's renewal did not help, and that is true
    /// of the sign-in whatever is held now. Its plugin is told, AND NOBODY
    /// IS LED YET: the token held may be one the node takes. It is not:
    /// the next refused read goes out once, is told AND LEADS, and nothing
    /// is signed for it. THE FAULT: nothing stopped where another token is
    /// held, and a second sign-in at the next read; a terminal led to the
    /// sign-in before the token it holds was refused.
    #[tokio::test]
    async fn a_renewal_that_did_not_help_stops_whatever_token_is_held_by_then() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, home, lines) =
            a_session("another-held", false, SignIn::Gives, &takes, true).await;
        reads(&mut driver, &plugin, 1, "query");
        // Until this process's sign-in was given its token: the read is
        // sent again with it, and that send has no answer yet.
        let end = Instant::now() + Duration::from_secs(60);
        while driver.node.token.get().as_deref() == Some(OLD) && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        let held = driver.node.token.get();
        let first = (
            answered_within(&mut driver, &plugin, 1, &lines, (1, 2)).await,
            led_to(&driver),
        );
        reads(&mut driver, &plugin, 2, "query");
        let next = (
            answered_within(&mut driver, &plugin, 2, &lines, (1, 3)).await,
            led_to(&driver),
        );
        let told = Err(NOT_TAKEN.to_string());
        assert_eq!(
            (
                over,
                held.as_deref(),
                first,
                next,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE)
            ),
            (
                false,
                Some("another-terminals"),
                (told.clone(), (false, false, false)),
                (told, (false, false, true)),
                1,
                3
            )
        );
    }

    /// THE BOUND: FOR ONE SIGN-IN OF A PERSON THIS PROCESS SIGNS IN ONCE on
    /// a node that takes no token, however many tokens the home's other
    /// terminals write to its file and however many reads a plugin makes.
    /// Another terminal of the home writes a new token at EVERY read the
    /// node gets, and the node takes none of them. The first read goes out
    /// three times (with the token it had, with the file's, with the one
    /// this process's sign-in was given), and the terminal is led to the
    /// sign-in, ONCE: what its screen took is not said again. Each later
    /// read goes out twice and no more (with the token held, and once with
    /// the newest of the file's: a send signs nothing) and is told. One
    /// sign-in in all. THE FAULT: a stop that another token in the file
    /// lifts, so that the terminals of one home sign in turn about for as
    /// long as a plugin reads; a read sent again for every token the file
    /// has next; a terminal led again at every read.
    #[tokio::test]
    async fn on_a_node_that_takes_no_token_one_sign_in_is_made_whatever_the_file_has_next() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, home, lines) =
            a_session("the-bound", false, SignIn::Gives, &takes, true).await;
        let (dir, written) = (home.0.clone(), AtomicUsize::new(0));
        takes.at_each_read(move || {
            let n = written.fetch_add(1, Ordering::SeqCst) + 1;
            the_home_at_says(&dir, &format!("another-terminals-{n}"), 4);
        });
        let mut found = Vec::new();
        for (number, most) in [(1, 3), (2, 5), (3, 7), (4, 9)] {
            reads(&mut driver, &plugin, number, "query");
            let told = answered_within(&mut driver, &plugin, number, &lines, (1, most)).await;
            // (As a terminal's screen takes what it is told: once.)
            let led = std::mem::take(&mut driver.terminal(0).sign_in_not_taken);
            found.push((
                told,
                led,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
            ));
        }
        let told = Err(NOT_TAKEN.to_string());
        assert_eq!(
            found,
            [
                (told.clone(), true, 1, 3),
                (told.clone(), false, 1, 5),
                (told.clone(), false, 1, 7),
                (told, false, 1, 9)
            ]
        );
    }

    /// TWO TERMINALS OF ONE HOME DO NOT SIGN IN TURN ABOUT. Each is a
    /// process of its own on the same home, with the same key, and the
    /// node takes no token. Each signs in ONCE: the node gets two sign-ins
    /// for the two, however many reads their plugins make after, each
    /// plugin is told every time, and each terminal is led to the sign-in.
    /// (Otherwise each one's token in the home's file lifts the other's
    /// stop, and each signs in again at its next read, for as long as
    /// either reads.) THE FAULT: the same: a stop that holding another
    /// token lifts.
    #[tokio::test]
    async fn two_terminals_of_one_home_sign_in_once_each_on_a_node_that_takes_no_token() {
        let takes = Takes::of(&[]);
        let (mut one, plugin_one, home, lines) =
            a_session("two-terminals", false, SignIn::Gives, &takes, true).await;
        // The home's other terminal: a process of its own on the same
        // home, at the same node, with the same key in the same vault,
        // AND WITH A HOLDER OF THE TOKEN OF ITS OWN, as a process has.
        let (mut two, plugin_two, _the_same_home) =
            a_driver_at(home.0.clone(), false, "alice", "shop");
        (two.vault, two.key, two.node) = (one.vault.clone(), one.key.clone(), one.node.fixed());
        two.note_session();
        let (mut told, mut most) = (Vec::new(), 0);
        for number in 1..=3 {
            for (driver, plugin) in [(&mut one, &plugin_one), (&mut two, &plugin_two)] {
                // (A read goes out three times at most, and twice at most
                // once the renewals stopped.)
                most += if number == 1 { 3 } else { 2 };
                reads(driver, plugin, number, "query");
                told.push(answered_within(driver, plugin, number, &lines, (2, most)).await);
            }
        }
        assert_eq!(
            (told, count(&lines, LOGIN_LINE), led_to(&one), led_to(&two)),
            (
                vec![Err(NOT_TAKEN.to_string()); 6],
                2,
                (false, false, true),
                (false, false, true)
            )
        );
    }

    /// A TOKEN THE NODE ANSWERS ON A FIRST SEND LIFTS NOTHING. (A node
    /// whose gate is off answers a token it no longer takes too, as
    /// nobody: until the node marks such an answer, a plain answer proves
    /// nothing of the token.) After a renewal that did not help, another
    /// terminal's token is taken at a look and the node takes it: the next
    /// read is answered at once. When that token's time is over, the next
    /// refused read is told at once and nothing is signed: the stop stood
    /// all the while. THE FAULT: the stop lifted by any answer.
    #[tokio::test]
    async fn an_answer_to_a_first_send_does_not_lift_what_a_renewal_that_did_not_help_stopped() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, home, lines) =
            a_session("first-send", false, SignIn::Gives, &takes, true).await;
        reads(&mut driver, &plugin, 1, "query");
        let stopped = answered_within(&mut driver, &plugin, 1, &lines, (1, 2)).await;
        the_home_says(&home, "another-terminals", 4);
        takes.now(&["another-terminals"]);
        let over = driver.look_at_session();
        reads(&mut driver, &plugin, 2, "query");
        let at_once = (
            answered_within(&mut driver, &plugin, 2, &lines, (1, 3)).await,
            count(&lines, READ_LINE),
        );
        // That token's time is over; the node would take what it gives.
        takes.now(&[GIVEN]);
        reads(&mut driver, &plugin, 3, "query");
        let after = (
            answered_within(&mut driver, &plugin, 3, &lines, (1, 4)).await,
            count(&lines, LOGIN_LINE),
            count(&lines, READ_LINE),
        );
        let told = Err(NOT_TAKEN.to_string());
        assert_eq!(
            (over, stopped, at_once, after),
            (
                false,
                told.clone(),
                (Ok(psio::to_pssz(&ANSWER.to_vec())), 3),
                (told, 1, 4)
            )
        );
    }

    /// A request that went with `token`, as the helpers of these tests
    /// tell what a request carried.
    fn with(token: &str) -> std::result::Result<Option<String>, String> {
        Ok(Some(token.to_string()))
    }

    /// AN APP'S FILE IS ASKED FOR WITH THE TOKEN THE SESSION HOLDS THEN.
    /// The apps' own way to the node (which fetches an app's files on
    /// threads of its own) keeps no copy of the token. Shop's plugin file
    /// is asked for with the token the session began with; after this
    /// process's renewal (a refused read), with the token the node gave;
    /// after another terminal's renewal taken at a look, with that one.
    /// THE FAULT: a copy of the token made when the driver was made; the
    /// holder replaced, not written, at a renewal or at a look: an app's
    /// file asked for with a token the node no longer takes, for as long
    /// as the process lives.
    #[tokio::test]
    async fn an_apps_file_is_asked_for_with_the_token_the_session_holds_then() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, home, played) =
            a_session_at_its_node("apps-file", false, SignIn::Gives, &takes, true).await;
        apps_reach_the_node(&mut driver);
        let mut asked_with = vec![an_apps_file_is_asked_for(&mut driver, &played).await];
        reads(&mut driver, &plugin, 1, "query");
        let renewed = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        asked_with.push(an_apps_file_is_asked_for(&mut driver, &played).await);
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        asked_with.push(an_apps_file_is_asked_for(&mut driver, &played).await);
        assert_eq!(
            (asked_with, renewed, over),
            (
                vec![
                    with(OLD),
                    with("alices-renewed-1"),
                    with("another-terminals")
                ],
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                false
            )
        );
    }

    /// THE EVENT SOCKET SAYS WHO IS ASKING WITH THE TOKEN THE SESSION HOLDS
    /// WHEN IT CONNECTS. The socket's first connection names the token the
    /// session began with. The sign-in is renewed (a refused read), and
    /// the connection is lost: the next connection names THE TOKEN THE
    /// NODE GAVE AT THE RENEWAL. THE FAULT: the socket's task with a copy
    /// of the token of its own, made when the socket was first opened, so
    /// that every later connection of a terminal that lives long names a
    /// token the node no longer takes.
    #[tokio::test]
    async fn after_a_renewal_the_event_sockets_next_connection_names_the_new_token() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, mut played) =
            a_session_at_its_node("the-socket", false, SignIn::Gives, &takes, true).await;
        driver.events_socket();
        let (first, connection) = the_next_hello(&mut played).await;
        reads(&mut driver, &plugin, 1, "query");
        let renewed = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        // The connection is lost: the client connects again of itself.
        drop(connection);
        let (second, _connection) = the_next_hello(&mut played).await;
        assert_eq!(
            (first, renewed, second),
            (
                with(OLD),
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                with("alices-renewed-1")
            )
        );
    }

    /// `node` asks shop's site for its plugin file: the token that request
    /// carried, as the test's node got it. Err: the node got no such
    /// request.
    async fn a_file_is_asked_by(
        node: &Node,
        played: &Played,
    ) -> std::result::Result<Option<String>, String> {
        let before = the_tokens_files_were_asked_with(played).len();
        // (The test's node has no such file: only the request counts.)
        let path = format!("/{}", crate::apps::PLUGIN_FILE);
        let _ = node.fetch_if_changed("shop", &path, None).await;
        the_tokens_files_were_asked_with(played)
            .get(before)
            .cloned()
            .ok_or("no file was asked for".to_string())
    }

    /// THE HOME'S SIDE OF A CARRY SENDS THE TOKEN THE SESSION HOLDS WHEN
    /// IT SENDS. A carry is asked of a living session: the side on the
    /// home's own network is made from what that session is
    /// ([`crate::across::home_side`], [`crate::across::Side::args`]), and
    /// its client sends the session's token AS IT IS THEN: the one the
    /// session began with; after the session's renewal while the side is
    /// open, the one the node gave; after another terminal's renewal taken
    /// at a look, that one. THE FAULT: the side made with a copy of the
    /// token the session held when the carry was asked for (or held when
    /// the driver was made).
    #[tokio::test]
    async fn the_home_side_of_a_carry_sends_the_token_the_session_holds_then() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, home, played) =
            a_session_at_its_node("carry", false, SignIn::Gives, &takes, true).await;
        apps_reach_the_node(&mut driver);
        let (here, setup) = crate::across::home_side(&driver);
        let side = crate::across::Side::args(&setup, &here)
            .and_then(|args| args.node())
            .unwrap();
        let mut sent = vec![a_file_is_asked_by(&side, &played).await];
        reads(&mut driver, &plugin, 1, "query");
        let renewed = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        sent.push(a_file_is_asked_by(&side, &played).await);
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        sent.push(a_file_is_asked_by(&side, &played).await);
        assert_eq!(
            (sent, renewed, over),
            (
                vec![
                    with(OLD),
                    with("alices-renewed-1"),
                    with("another-terminals")
                ],
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                false
            )
        );
    }

    /// A READ IS REFUSED FOR THE TOKEN IT WENT WITH, whatever the session
    /// holds when the refusal comes. While a read is at the node with the
    /// token the session began with, another terminal's renewal is taken
    /// (the holder has its token, which the node takes). The read is
    /// refused: for the token it carried, not for the one held now. So it
    /// is sent again with the one held now, and answered, and NOTHING IS
    /// SIGNED; by each of the three calls a plugin reads its own service
    /// with. THE FAULT: the refusal taken as one of the token held when it
    /// comes, so that a token never tried is taken for refused, and this
    /// process signs in for nothing (and, on such a node, ends told
    /// `not-signed-in`).
    #[tokio::test]
    async fn a_read_is_refused_for_the_token_it_went_with_not_for_the_one_held_by_then() {
        let mut found = Vec::new();
        for method in ["query", "read", "read_at"] {
            let takes = Takes::of(&["another-terminals"]);
            let name = format!("went-with-{method}");
            let (mut driver, plugin, home, lines) =
                a_session(&name, false, SignIn::Gives, &takes, true).await;
            // While a read is at the node: another terminal renewed the
            // sign-in, and this session took its token (as a look takes
            // it: into the holder).
            let (dir, holder) = (home.0.clone(), driver.node.token.clone());
            takes.at_each_read(move || {
                the_home_at_says(&dir, "another-terminals", 4);
                holder.set(Some("another-terminals".to_string()));
            });
            reads(&mut driver, &plugin, 1, method);
            found.push((
                answered_within(&mut driver, &plugin, 1, &lines, (0, 2)).await,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
            ));
        }
        let stamped = psio::to_pssz(&Stamped {
            body: ANSWER.to_vec(),
            block: None,
        });
        assert_eq!(
            found,
            [
                (Ok(psio::to_pssz(&ANSWER.to_vec())), 0, 2),
                (Ok(stamped.clone()), 0, 2),
                (Ok(stamped), 0, 2)
            ]
        );
    }

    /// THE RENEWAL'S SIGN-IN ASKS THE NODE AS NOBODY. What the sign-in
    /// asks of the node (the head, the account's record, the key checkers,
    /// the login itself) goes WITHOUT A TOKEN: the one the node has just
    /// refused is not presented once more. (The account's record is what
    /// a client with a token asks as that account: it was asked for, once,
    /// and without one.) THE FAULT: the sign-in made with the session's
    /// own client, token and all.
    #[tokio::test]
    async fn the_renewals_sign_in_asks_the_node_as_nobody() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("as-nobody", false, SignIn::Gives, &takes, true).await;
        reads(&mut driver, &plugin, 1, "query");
        let renewed = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        let (records, with_a_token) = what_sign_ins_asked(&played);
        assert_eq!(
            (renewed, records, with_a_token),
            (Ok(psio::to_pssz(&ANSWER.to_vec())), 1, vec![])
        );
    }

    /// WHAT THE SIGN-INS ASKED OF THE NODE (the head, the account's record,
    /// the key checkers, the login itself): how often the account's record
    /// was asked for, and every such request that carried a token, with
    /// the token.
    fn what_sign_ins_asked(played: &Played) -> (usize, Vec<(String, String)>) {
        let (mut records, mut with_a_token) = (0, Vec::new());
        for request in played.requests.lock().unwrap().iter() {
            let line = the_line_of(request);
            let record = is_record_asked(&line, request);
            records += usize::from(record);
            let of_a_sign_in =
                record || [HEAD_LINE, CHECKERS_LINE, LOGIN_LINE].contains(&line.as_str());
            if let (true, Some(token)) = (of_a_sign_in, the_token_sent(request)) {
                with_a_token.push((line, token));
            }
        }
        (records, with_a_token)
    }

    /// THE HOST'S OTHER TWO SIGN-INS ASK THE NODE AS NOBODY TOO, while the
    /// session holds a token: the sign-in screen's trial of a key
    /// ([`Driver::try_sign_in`]), and the trial of the session's own key
    /// when a session opens ([`Driver::check_key`]). Each asks for the
    /// account's record once, and nothing either asks carries the
    /// session's token. THE FAULT: either made with the session's own
    /// client, token and all.
    #[tokio::test]
    async fn the_sign_in_screen_and_the_trial_of_the_key_ask_the_node_as_nobody() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _plugin, _home, played) =
            a_session_at_its_node("trials-as-nobody", false, SignIn::Gives, &takes, true).await;
        let screen = driver.try_sign_in("alice", "alice").await;
        driver.check_key();
        let end = Instant::now() + Duration::from_secs(60);
        while count(&played.lines, LOGIN_LINE) < 2 && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let (records, with_a_token) = what_sign_ins_asked(&played);
        assert_eq!(
            (
                screen.map_err(|error| format!("{error:#}")),
                count(&played.lines, LOGIN_LINE),
                records,
                with_a_token
            ),
            (Ok(()), 2, 2, vec![])
        );
    }

    /// The tokens the node of these tests gives at its first sign-in and
    /// at its second ([`SignIn::Gives`]).
    const FIRST_GIVEN: &str = "alices-renewed-1";
    const SECOND_GIVEN: &str = "alices-renewed-2";

    /// Reads that went with `tokens`, in this order, as
    /// [`the_tokens_reads_went_with`] tells them.
    fn went_with(tokens: &[&str]) -> Vec<Option<String>> {
        tokens.iter().map(|token| Some(token.to_string())).collect()
    }

    /// NO SECOND SIGN-IN BEFORE THE VERDICT. The read sent again with the
    /// token this process's sign-in was given has no answer yet: the node
    /// holds it back, for the whole test. A second read goes out with that
    /// token and is refused. NOTHING IS SIGNED FOR IT: it goes out once
    /// more with the same token, twice in all, and the node answers it:
    /// the plugin has the answer, one sign-in in all. AND THAT ANSWER IS
    /// THE VERDICT, though the first read sent again still has none: when
    /// the token's time is over, the next refused read is renewed for by
    /// one new sign-in and answered. THE FAULT: a second sign-in for a
    /// read refused before the first one's verdict; "no verdict yet" that
    /// an answer does not end, so that the token's honest end leads to the
    /// sign-in screen.
    #[tokio::test]
    async fn a_read_refused_with_the_given_token_before_its_verdict_is_sent_once_more_and_nothing_is_signed(
    ) {
        use Then::{Answered, Held, Refused};
        let takes = Takes::of(&[]);
        takes.the_next_reads_go(&[Refused, Held, Refused, Answered]);
        let (mut driver, plugin, _home, mut played) =
            a_session_at_its_node("before-the-verdict", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        reads(&mut driver, &plugin, 1, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        reads(&mut driver, &plugin, 2, "query");
        let second = (
            answered_within(&mut driver, &plugin, 2, &lines, (1, 4)).await,
            count(&lines, LOGIN_LINE),
            the_tokens_reads_went_with(&played),
        );
        // That token's time is over; the node takes what it gives next.
        takes.now(&[SECOND_GIVEN]);
        reads(&mut driver, &plugin, 3, "query");
        let third = (
            answered_within(&mut driver, &plugin, 3, &lines, (2, 6)).await,
            count(&lines, LOGIN_LINE),
            count(&lines, READ_LINE),
        );
        let answer = psio::to_pssz(&ANSWER.to_vec());
        assert_eq!(
            (
                carried_by(&held),
                second,
                third,
                the_answer(&plugin, 1),
                led_to(&driver)
            ),
            (
                Some(FIRST_GIVEN),
                (
                    Ok(answer.clone()),
                    1,
                    went_with(&[OLD, FIRST_GIVEN, FIRST_GIVEN, FIRST_GIVEN])
                ),
                (Ok(answer), 2, 6),
                Err("no answer".to_string()),
                (false, false, false)
            )
        );
    }

    /// THE GIVEN TOKEN REFUSED ONCE MORE IS THE VERDICT, WHOEVER'S READ IT
    /// WAS. The first read sent again with the given token is held back by
    /// the node. A second read goes out with that token and is refused,
    /// goes out once more and is refused again: THE RENEWAL DID NOT HELP.
    /// Its plugin is told, the terminal is led to the sign-in, the read
    /// went out twice and no more, one sign-in in all. The next refused
    /// read is told at once. THEN THE NODE LETS THE HELD ANSWER GO.
    /// Answered: its plugin has the answer and the stop is lifted (a
    /// refused read answered on its send again): the next refused read is
    /// renewed for by one new sign-in. Refused: its plugin is told and
    /// NOTHING MORE HAPPENS: nobody is led again, and the next refused
    /// read is told at once, with nothing signed. THE FAULT: the read sent
    /// once more not taken as this process's own last send, so that it
    /// goes out again and again; a late refusal that leads again or signs.
    #[tokio::test]
    async fn the_given_token_refused_once_more_stops_and_the_held_answer_lifts_the_stop_only_if_answered(
    ) {
        use Then::{Held, Refused};
        let mut found = Vec::new();
        for (name, then_answered) in [
            ("stopped-then-answered", true),
            ("stopped-then-refused", false),
        ] {
            let takes = Takes::of(&[]);
            takes.the_next_reads_go(&[Refused, Held, Refused, Refused]);
            let (mut driver, plugin, _home, mut played) =
                a_session_at_its_node(name, false, SignIn::Gives, &takes, true).await;
            let lines = played.lines.clone();
            reads(&mut driver, &plugin, 1, "query");
            let held = the_read_held_back(&mut driver, &mut played).await;
            reads(&mut driver, &plugin, 2, "query");
            let second = (
                answered_within(&mut driver, &plugin, 2, &lines, (1, 4)).await,
                // (As a terminal's screen takes what it is told: once.)
                std::mem::take(&mut driver.terminal(0).sign_in_not_taken),
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
            );
            reads(&mut driver, &plugin, 3, "query");
            let third = (
                answered_within(&mut driver, &plugin, 3, &lines, (1, 5)).await,
                count(&lines, READ_LINE),
            );
            let_go(held, then_answered).await;
            let first = (
                answered_within(&mut driver, &plugin, 1, &lines, (1, 5)).await,
                driver.term(0).sign_in_not_taken,
            );
            // The node takes what it gives next, and no other.
            takes.now(&[SECOND_GIVEN]);
            reads(&mut driver, &plugin, 4, "query");
            let fourth = (
                answered_within(&mut driver, &plugin, 4, &lines, (2, 7)).await,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
                driver.term(0).sign_in_not_taken,
            );
            found.push((second, third, first, fourth));
        }
        let told = Err(NOT_TAKEN.to_string());
        let answer = Ok(psio::to_pssz(&ANSWER.to_vec()));
        let (second, third) = ((told.clone(), true, 1, 4), (told.clone(), 5));
        assert_eq!(
            found,
            [
                (
                    second.clone(),
                    third.clone(),
                    (answer.clone(), false),
                    (answer, 2, 7, false)
                ),
                (second, third, (told.clone(), false), (told, 1, 6, false))
            ]
        );
    }

    /// A READ ENDS BY ITS OWN SECOND SEND, WHATEVER BECOMES OF THE FIRST
    /// READ'S. The first read sent again with the given token is never
    /// answered: the node holds it back for the whole test. A second read
    /// is refused with that token and goes out once more; the node fails
    /// that send for a reason of its own (503): the plugin is told that
    /// refusal, nothing is signed, AND THERE IS STILL NO VERDICT: a
    /// failure says nothing of the token. So a third read refused with the
    /// token goes out once more too, and is answered. One sign-in in all;
    /// the first read has no answer to the end. THE FAULT: a read that
    /// waits for the first one's verdict (it would never end); a failure
    /// taken for the verdict, so that the next refused read signs in
    /// again.
    #[tokio::test]
    async fn a_read_ends_by_its_own_second_send_and_a_send_that_fails_otherwise_is_no_verdict() {
        use Then::{Answered, Fails, Held, Refused};
        let takes = Takes::of(&[]);
        takes.the_next_reads_go(&[Refused, Held, Refused, Fails, Refused, Answered]);
        let (mut driver, plugin, _home, mut played) =
            a_session_at_its_node("its-own-send", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        reads(&mut driver, &plugin, 1, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        let mut found = Vec::new();
        for (number, most) in [(2, 4), (3, 6)] {
            reads(&mut driver, &plugin, number, "query");
            found.push((
                answered_within(&mut driver, &plugin, number, &lines, (1, most)).await,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
            ));
        }
        let failed = "refused: the node refused the query (503): the node is stopping";
        assert_eq!(
            (
                carried_by(&held),
                found,
                the_answer(&plugin, 1),
                led_to(&driver)
            ),
            (
                Some(FIRST_GIVEN),
                vec![
                    (Err(failed.to_string()), 1, 4),
                    (Ok(psio::to_pssz(&ANSWER.to_vec())), 1, 6)
                ],
                Err("no answer".to_string()),
                (false, false, false)
            )
        );
    }

    /// A READ WHOSE REFUSAL COMES AFTER THE STOP IS TOLD AT ONCE. Two reads
    /// go out with the token the session began with. The node refuses one
    /// at once and holds the other's answer back. For the first, this
    /// process signs in, sends it again with the token given, and is
    /// refused: the renewal did not help. THEN the node refuses the read
    /// it held. That read went with the old token, and this client holds
    /// the given one, WHICH THE NODE HAS REFUSED ALREADY: the read is not
    /// sent with it, and its plugin is told at once. Three reads in all,
    /// one sign-in. THE FAULT: under the stop, a read sent again with this
    /// process's own given token as if it were another terminal's that
    /// was never tried: a fourth read.
    #[tokio::test]
    async fn a_read_whose_refusal_comes_after_the_stop_is_told_at_once_and_not_sent_with_the_given_token(
    ) {
        use Then::{Held, Refused};
        let takes = Takes::of(&[]);
        takes.the_next_reads_go(&[Refused, Held]);
        let (mut driver, plugin, _home, mut played) =
            a_session_at_its_node("late-refusal", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        reads(&mut driver, &plugin, 1, "query");
        reads(&mut driver, &plugin, 2, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        // Until one of the two is told. (Which of them the node got first
        // is not this test's: both went with the same token.)
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(1).is_empty() && plugin.replies(2).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let (stopped, late) = match plugin.replies(1).is_empty() {
            true => (2, 1),
            false => (1, 2),
        };
        let before = (
            the_answer(&plugin, stopped),
            the_answer(&plugin, late),
            led_to(&driver),
            the_tokens_reads_went_with(&played),
        );
        let carried = carried_by(&held).map(str::to_string);
        let_go(held, false).await;
        let after = (
            answered_within(&mut driver, &plugin, late, &lines, (1, 3)).await,
            count(&lines, LOGIN_LINE),
            count(&lines, READ_LINE),
        );
        let told = Err(NOT_TAKEN.to_string());
        assert_eq!(
            (carried.as_deref(), before, after),
            (
                Some(OLD),
                (
                    told.clone(),
                    Err("no answer".to_string()),
                    (false, false, true),
                    went_with(&[OLD, OLD, FIRST_GIVEN])
                ),
                (told, 1, 3)
            )
        );
    }

    /// ONCE THE NODE TOOK THE GIVEN TOKEN, ITS LATER REFUSAL IS RENEWED
    /// FOR. The read sent again with the token this process's sign-in was
    /// given is answered: that is the verdict, and "no verdict yet" is
    /// over. When that token's time is over, the next read refused with
    /// it is renewed for by ONE NEW SIGN-IN and answered; nobody is led
    /// anywhere. THE FAULT: such a read sent once more with the token
    /// whose time is over, refused, and ended in the stop and the sign-in
    /// screen, for what one sign-in mends.
    #[tokio::test]
    async fn once_the_node_took_the_given_token_its_later_refusal_is_renewed_for_by_one_new_sign_in(
    ) {
        let takes = Takes::of(&[FIRST_GIVEN]);
        let (mut driver, plugin, _home, lines) =
            a_session("taken-then-over", false, SignIn::Gives, &takes, true).await;
        reads(&mut driver, &plugin, 1, "query");
        let first = (
            answered_within(&mut driver, &plugin, 1, &lines, (1, 2)).await,
            count(&lines, LOGIN_LINE),
        );
        // That token's time is over; the node takes what it gives next.
        takes.now(&[SECOND_GIVEN]);
        reads(&mut driver, &plugin, 2, "query");
        let second = (
            answered_within(&mut driver, &plugin, 2, &lines, (2, 4)).await,
            count(&lines, LOGIN_LINE),
            count(&lines, READ_LINE),
        );
        let answer = psio::to_pssz(&ANSWER.to_vec());
        assert_eq!(
            (
                first,
                second,
                led_to(&driver),
                driver.node.token.get().as_deref()
            ),
            (
                (Ok(answer.clone()), 1),
                (Ok(answer), 2, 4),
                (false, false, false),
                Some(SECOND_GIVEN)
            )
        );
    }

    /// AN ANSWER TO A FIRST SEND IS NO VERDICT. (A door open to anybody
    /// answers a token the node does not take: until the node marks such
    /// an answer, a plain answer proves nothing of the token.) The first
    /// read sent again with the given token is held back by the node. A
    /// second read goes out with that token and is answered at once. THERE
    /// IS STILL NO VERDICT: a third read refused with the token is sent
    /// once more and answered, and nothing is signed. One sign-in in all.
    /// THE FAULT: "no verdict yet" ended by any answer, so that the third
    /// read signs in again while the first one's send has no answer.
    #[tokio::test]
    async fn an_answer_to_a_first_send_is_no_verdict_on_the_given_token() {
        use Then::{Answered, Held, Refused};
        let takes = Takes::of(&[]);
        takes.the_next_reads_go(&[Refused, Held, Answered, Refused, Answered]);
        let (mut driver, plugin, _home, mut played) =
            a_session_at_its_node("a-first-send", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        reads(&mut driver, &plugin, 1, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        let mut found = Vec::new();
        for (number, most) in [(2, 3), (3, 5)] {
            reads(&mut driver, &plugin, number, "query");
            found.push((
                answered_within(&mut driver, &plugin, number, &lines, (1, most)).await,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
            ));
        }
        let answer = psio::to_pssz(&ANSWER.to_vec());
        assert_eq!(
            (carried_by(&held), found, the_answer(&plugin, 1)),
            (
                Some(FIRST_GIVEN),
                vec![(Ok(answer.clone()), 1, 3), (Ok(answer), 1, 5)],
                Err("no answer".to_string())
            )
        );
    }

    /// ONLY THIS PROCESS'S OWN TOKEN IS SENT ONCE MORE. The first read sent
    /// again with the given token is held back by the node, and another
    /// terminal of the home renews the sign-in meanwhile: the home's file
    /// has its token. A second read goes out with the given token and is
    /// refused; the look takes the other terminal's token and the read
    /// goes out with that, refused too. THAT ONE IS NOT SENT ONCE MORE:
    /// it is a token of the file's, and the read goes on as a read refused
    /// with one always did, to this process's own sign-in, and out a third
    /// time with the token given then, answered. Three sends for the read
    /// and no more. (This is the window left open: before the verdict,
    /// with two terminals on one home, this process signs in a second
    /// time. What is held here is its bound.) THE FAULT: a read sent once
    /// more with whatever token this client holds while there is no
    /// verdict: with a refused token of the file's it goes out again and
    /// again.
    #[tokio::test]
    async fn before_the_verdict_a_read_refused_with_another_terminals_token_too_is_not_sent_once_more(
    ) {
        use Then::{Held, Refused};
        let takes = Takes::of(&[SECOND_GIVEN]);
        takes.the_next_reads_go(&[Refused, Held]);
        let (mut driver, plugin, home, mut played) =
            a_session_at_its_node("the-files-newer", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        reads(&mut driver, &plugin, 1, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        // Another terminal of the home renewed the sign-in (the number it had).
        the_home_says(&home, "another-terminals", 4);
        reads(&mut driver, &plugin, 2, "query");
        let second = (
            answered_within(&mut driver, &plugin, 2, &lines, (2, 5)).await,
            count(&lines, LOGIN_LINE),
            the_tokens_reads_went_with(&played),
        );
        assert_eq!(
            (carried_by(&held), second, the_answer(&plugin, 1)),
            (
                Some(FIRST_GIVEN),
                (
                    Ok(psio::to_pssz(&ANSWER.to_vec())),
                    2,
                    went_with(&[
                        OLD,
                        FIRST_GIVEN,
                        FIRST_GIVEN,
                        "another-terminals",
                        SECOND_GIVEN
                    ])
                ),
                Err("no answer".to_string())
            )
        );
    }
}
