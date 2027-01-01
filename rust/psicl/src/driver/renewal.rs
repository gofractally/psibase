//! THE QUIET RENEWAL OF THE HOME'S OWN SIGN-IN.
//!
//! A node gives a token at sign-in and takes it for a while: until the
//! account's key or its program is replaced, or until the token's time is
//! over. Then it passes the token over, and SAYS SO ON THE ANSWER to a
//! request that carried it, WITH ITS SIGN (gofractally/psibase#3440;
//! `node.rs`, [`QueryRefused::of_the_sign_in`]), whatever that answer's
//! status: the 401 of a node that answers only the signed-in, the 200 of
//! one that serves everybody. ONLY THE SIGN IS THE SIGN-IN'S: a status is
//! a service's to write, and its own 401 or 403 is its word about that
//! read, told the plugin as that read's refusal. (A request that carried
//! NO token can get no sign: there the node's 401 says "sign in", as it
//! always did, and a 403 is the answerer's word there too.) The sign is
//! no error to put before anybody while this terminal holds the
//! account's key open:
//! the host signs in again, as a person's `psicl login` does and with the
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
//!   `not-signed-in` and no screen comes up; the next refused read or
//!   transaction tries again. AN EVENT SOCKET WHOSE CONNECTION WAITED FOR
//!   IT RESTS, AND A SUBSCRIPTION BEGINS NO SIGN-IN FOR IT until a moment
//!   of the person's that comes after a wait
//!   ([`Driver::stopped_for_the_socket`]).
//! - NOBODY IS SIGNED IN, or the session names no key: there is no sign-in
//!   of the home's to renew. As before: `not-signed-in`. And where nobody
//!   is signed in, A SUCCESS THAT CAME WITH THE SIGN IS HANDED ON: the
//!   node made it for nobody, and the asker is nobody
//!   ([`Node::asked_by_nobody`]).
//!
//! WHICH REQUESTS: a client plugin's reads of its own service (`query`,
//! `read`, `read_at`: [`Driver::read_answered`]), THE HOST'S OWN READ OF
//! WHAT ACCOUNTS ARE CALLED, made for a plugin's `account_of` or
//! `account_names` (the same road, with that call in the read's place:
//! gofractally/psibase#3499), a transaction the node
//! did not try for want of a session ([`Driver::push_answered`]), a
//! query on the event socket that the node answers 401
//! ([`Driver::query_not_taken`]), and an app's file its site refuses for
//! the sign-in ([`Driver::fetched`]). The renewal itself is one sign-in at a
//! time at a holder of the token, whichever driver on it is refused: what
//! is refused while it is made waits for it, and each is sent again once.
//!
//! A QUERY ON THE EVENT SOCKET names the token the session holds when it
//! is sent (`events.rs`), and the node's answer 401 to it, by the status
//! alone, goes the road of a refused read, in every step and under the
//! same bounds, with the subscription in the read's place. ASKED AGAIN
//! means the same query, under the same number, ON THE SAME CONNECTION,
//! with the token held then: the plugin's call stays open, is told nothing
//! meanwhile and has ONE answer, and no other subscription on the socket
//! is touched. Where it ends in the sign-in the plugin is told in the
//! read's kind and sentence, and the app's next subscription is held back
//! as after any that came to nothing. Every other status is the service's
//! word, as before.
//!
//! THE EVENT SOCKET'S CONNECTION says who is asking in its first message,
//! and a node closes one whose token it does not take with the code 4401.
//! (The token the node holds the connection to: the last that connection
//! named that the node took, a query's among them.)
//! That goes the same road, with the connection in the read's place
//! ([`Driver::hello_not_taken`]). SENT AGAIN is connected again, with
//! another token: the node's first message on that connection is the
//! verdict "answered", and a 4401 once more with the token given is the
//! renewal that did not help. THE SOCKET NEVER PRESENTS A TOKEN IT WAS
//! CLOSED FOR, AND NO CLOCK CONNECTS IT AFTER A 4401. Where the road ends
//! without another token IT RESTS: the subscriptions its connection left
//! unanswered are told as a read is, the screen says "not live". What
//! moves it then: the session comes to hold another token, or a plugin
//! subscribes, which goes the road again without a connection. Two steps
//! are its own. A connection is not made once more with a token that has
//! no verdict yet; the close is the verdict. And WHERE A SIGN-IN OF THE
//! ACCOUNT'S THAT THE CONNECTION WAITED FOR COULD NOT BE MADE, A
//! SUBSCRIPTION BEGINS NO FURTHER ONE
//! ([`Driver::stopped_for_the_socket`]): its road ends where it would
//! come to a sign-in, and what was asked for is told, until a moment of
//! the person's that comes not sooner than the wait (that of an app's
//! held subscriptions: 2 s, doubling with each that could not be made, a
//! minute at most). The next subscription after that moment goes the
//! whole road again, and so does one that moment passes on. A
//! GUEST'S CONNECTION (nobody is signed in) gets one new guest's token
//! the same way and under the same bound, and nobody is led anywhere;
//! a guest's token that could not be had is asked for again at the next
//! subscription (no key signs for one).
//!
//! A TRANSACTION THE NODE DID NOT TRY FOR WANT OF A SESSION
//! ([`crate::node::PushAnswer::NoSession`]) goes the road of a refused
//! read, in every step and under the same bounds; what follows says "a
//! read" and means it too. THE SAME BYTES ARE PUSHED ONCE MORE, as they
//! were signed ([`super::Signed`]): a signature does not depend on the
//! token, nothing is signed again, and nothing can be applied twice, for
//! the node's word was that it looked at nothing. Two things are its own.
//! Where it ends in the sign-in its plugin is told so in the read's kind
//! and sentence, AND THAT NOTHING WAS APPLIED ([`untried`]). And A PUSH
//! THE NODE TRIES SAYS NOTHING OF THE TOKEN: a node tries a transaction
//! on its signatures, whatever token the request carries, as soon as its
//! head is at the block the push named. So a push that is tried on its
//! send again lifts no stop and is no verdict; only "not tried, for want
//! of a session" once more is one (refused). Where the transaction's own
//! time is over when the renewed sign-in is there, the node refuses it,
//! and the plugin is told that in the node's words: nothing is signed
//! anew without the person.
//!
//! AN APP'S FILE ITS SITE REFUSES FOR THE SIGN-IN (a client plugin, a
//! terminal view: the answer to a request that carried the token comes
//! with the node's sign, whatever its status) goes the
//! road of a refused read, under the same bounds, where a driver asks for
//! it ([`Driver::fetched`]). Three things are its own. THE DRIVER'S THREAD
//! WAITS for the file, so it waits for the sign-in too: the one that is
//! being made at the holder, by whichever driver, or the one this fetch
//! begins, whose answer is told on a channel of the fetch's own on the
//! holder's list ([`Driver::file_not_taken`]). Where the road ends in the
//! sign-in, WHOEVER ASKED HAS A PLAIN SENTENCE ([`EndedInTheSignIn`]) and
//! never the site's bare status: that the network no longer takes the
//! sign-in, or that the key was replaced. And A LIST OF APPS ENDS AT THE
//! FIRST FILE THAT ENDS IN THE SIGN-IN ([`Driver::with_a_view`]): no
//! sign-in is tried for each app of a list. Nobody signed in: as before,
//! the site's own answer, and no road; a file that came with the sign is
//! the asker's there. NOT ON THIS ROAD: a client plugin
//! the broker loads (when another plugin calls it first; the fuel app's,
//! at a transaction), and the look from time to time at whether a running
//! module changed (`driver.rs`). Both ask with the token held then and
//! renew nothing. The broker is told where its loader's fetch got no
//! answer about the file, a refusal for the sign-in and a site's own 401
//! or 403 among it, and asks for the fuel app's plugin again at the next
//! transaction (`loads`).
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
//! an answer without the node's sign does not say that the token was
//! taken (the sign is left off what a cache may keep). So, for one
//! sign-in of a person, on a node that takes no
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
//! A VERDICT, EITHER WAY, IS OF THE TOKEN THE SEND CARRIED. A send again
//! may be at the node for a long time, and this process may have been
//! given another token when its answer comes. REFUSED, it stops the
//! renewals, and ends "no verdict yet", only where it carried the token
//! this process was given last. ANSWERED, it ends "no verdict yet" only
//! where it carried that token, and lifts the stop only where it carried
//! that token or one of the home's file. A send that carried a token
//! given before the last renewal is its read's answer and no more.
//!
//! "THIS PROCESS" IS EVERY DRIVER ON ONE HOLDER OF THE TOKEN. A process
//! may run more than one driver at a network: the home's own, and the
//! home's side of a carry, which reaches the node with the home's holder
//! of the token and has a driver of its own, on a thread of its own
//! (`across.rs`). What the bounds above count is kept AT THE HOLDER,
//! beside the token and under its lock ([`Shared`]): the token given, "no
//! verdict yet", the stop, and that a sign-in is being made. So two
//! drivers refused at one moment make ONE sign-in: the second waits for
//! the first's. The sign-in's answer is kept there and told to every
//! driver on the holder that the node ever refused something
//! ([`keep_and_tell`]), by whatever made the sign-in, which may outlive the
//! driver that began it; each driver sends again what waits with it FOR
//! THAT SIGN-IN, and an event socket of its own that rests connects.
//! WHATEVER MAKES A SIGN-IN OWES THAT ANSWER ([`Owed`]): where it ends
//! without one (its thread panicked, its task was dropped), "could not be
//! made" is told in its place, and nothing waits for good. EACH
//! SIGN-IN AT A HOLDER HAS A NUMBER, which its answer carries, and each
//! thing that waits keeps the number it waits for: what waits for another
//! sign-in is left for that one's answer. (A driver may have begun its
//! own before its loop read another driver's "could not be made".) A
//! process with one driver begins a sign-in only when nothing of its own
//! waits, so all that waits with it waits for one. A verdict one driver
//! hears is every driver's, and so is the stop. EACH DRIVER KEEPS ITS OWN
//! ([`Renewal`]): what waits, with whose token each thing was sent again,
//! its event socket's state, and that ITS terminals were led for the stop
//! that stands. Two PROCESSES on one home are not one: each keeps all of
//! this for itself.
//!
//! A RENEWAL IS NO PERSON'S SIGN-IN. The home's session file keeps the
//! number of the sign-in a person made ([`crate::config::Session::sign_in`]);
//! a renewal writes the new token and leaves the number, so no terminal of
//! the home takes it for somebody signing in again
//! ([`Driver::look_at_session`]), and a broker process goes on taking the
//! terminals that come to it (its settings name which sign-in it is, never
//! the token).
//!
//! A RENEWAL'S TOKEN IS WRITTEN TO THE FILE THE SESSION'S SIGN-IN IS KEPT
//! IN, AND TO NO OTHER ([`KeptIn`]): the home's session file for the
//! home's own session; for a session beside it ([`crate::networks`];
//! [`Driver::session_beside`]) the file of the network that session is
//! on, under the same rule (the token, and nothing else of the file), and
//! never the home's. A file's sign-in is a session's own where it names
//! the network (by the chain's id), the account and the key the session
//! acts with ([`Driver::is_sign_in_of`]).
//!
//! THE TRIAL OF A SESSION'S KEY KEEPS ITS TOKEN. A terminal that opens
//! asks the node whether it still takes the key
//! ([`Driver::check_key`]): a whole sign-in, at a terminal's open. NOT
//! WHERE THE NODE ANSWERED IT WHILE THAT OPEN'S OWN LIST WAS MADE
//! ([`KeyTrial`]): a file of the home screen's list refused for the
//! sign-in, and the sign-in this driver's fetch began for it taken or
//! refused by the node, is that open's trial, and the open signs once.
//! The token the node gives a trial is the session's from then on, kept
//! as a renewal's is ([`Trial`]): at the holder, as the token this process
//! was given, and in the home's file under the number it had. So a session
//! that opens with a token whose time is over signs in once, not twice.
//! Two things are its own: it is kept only where the holder still has the
//! token the trial began with, and THERE IS NO "NO VERDICT YET" ON IT,
//! for nothing is sent again with it. A read refused with it is renewed
//! for, once, and a renewal that does not help is the stop. NO TRIAL IS
//! MADE FOR A SESSION THAT IS OVER: the home's session file is looked at
//! first, as before a transaction reaches the key, and where another
//! process ended this session the node is asked nothing and nothing is
//! signed ([`Driver::trial`]).
//!
//! THE TOKEN HAS ONE HOLDER ([`crate::node::Held`]). A renewal, and a look
//! that takes another terminal's, WRITE it there, and whatever sends the
//! token reads it there when it sends: an app's file fetched after, the
//! event socket's next connection, the home's side of a carry. None of
//! them keeps a copy. (A read's own client holds the token it went with,
//! alone, and so does the client of a file a driver asks for: the node's
//! refusal is of that token. A sign-in is made as nobody.)

use super::{told_the_plugin, Driver, Msg, Signed};
use crate::apps::{Apps, VIEW_FILE};
use crate::config::{Home, Session, WhichSignIn};
use crate::events;
use crate::node::{FileRefused, Held, Node, PushAnswer, QueryRefused, SIGN_IN_NOT_TAKEN};
use crate::vaultd::VaultClient;
use crate::wasm::Code;
use anyhow::{anyhow, Result};
use psibase::AccountNumber;
use psibase_broker::broker::{Broker, HostCall};
use psibase_client_plugin::{failure, kind};
use std::collections::HashMap;

/// What the renewal keeps between its steps FOR ONE DRIVER. (What it
/// keeps for every driver on the token's holder is there: [`Shared`].)
#[derive(Default)]
pub(super) struct Renewal {
    /// What of this driver's waits for a sign-in's answer ([`Sent`]), EACH
    /// WITH THE NUMBER OF THE SIGN-IN IT WAITS FOR ([`Shared`]): that
    /// sign-in is being made, or it has ended and this driver's loop has
    /// not read its answer yet ([`Msg::Renewed`]). Each is sent again, or
    /// told, when the loop reads THAT sign-in's answer
    /// ([`Driver::renewed`]); another sign-in's answer leaves it. Empty:
    /// nothing of this driver's waits for one.
    waiting: Vec<(u64, Sent)>,
    /// What was sent again, by the broker's number of the plugin's call
    /// (a read's, or the one a transaction answers), each with whose token
    /// it went ([`Again`]).
    again: HashMap<u64, Again>,
    /// The stop THIS DRIVER'S terminals were led to the sign-in for, by
    /// its number ([`Stop`]): once for each stop ([`Driver::lead_once`]).
    led: Option<u64>,
    /// THE EVENT SOCKET IS CLOSED FOR THE SIGN-IN: the node closed its
    /// connection 4401, and it waits for this driver's word. The token the
    /// node held that connection to, WHICH THE SOCKET NEVER PRESENTS
    /// AGAIN. None: it is not closed so.
    closed: Option<String>,
    /// With whose token the socket was told to connect ([`Again`]): that
    /// connection's first message is a send again, and what the node says
    /// to it goes by this ([`Driver::hello_taken`],
    /// [`Driver::hello_not_taken`]).
    hello: Option<Again>,
}

/// WHAT THE RENEWAL KEEPS FOR EVERY DRIVER ON ONE HOLDER OF THE TOKEN,
/// beside the token and under the holder's lock ([`crate::node::Held`]).
/// "This process" below is those drivers together.
#[derive(Default)]
pub(crate) struct Shared {
    /// The token the last sign-in of this process's was given (a
    /// renewal's, or the trial's of a session's key: [`Trial`]): what
    /// tells a token of this process's own from one taken from the home's
    /// file.
    given: Option<String>,
    /// NO VERDICT YET on that token: the node gave it at a sign-in, and
    /// has not said since whether it takes it. Set when a renewal's token
    /// is given ([`keep_and_tell`]); never for a trial's, which ends it
    /// ([`Trial::keep`]). Ended by the first verdict, whichever driver hears
    /// it, AND A VERDICT, EITHER WAY, IS OF THE TOKEN THE SEND CARRIED: a
    /// read sent again WITH THIS TOKEN that the node REFUSES for the
    /// sign-in ([`Driver::did_not_help`]), or ANSWERS
    /// ([`Driver::read_answered`]). A send again that carried another
    /// token ends nothing here: one of the home's file, or one this
    /// process was given before its last renewal. While it is so, a read
    /// refused with that token makes no sign-in: it is sent once more
    /// ([`Shared::road`], step 4).
    ///
    /// THE REFUSAL HAS TO END IT, though it sets the stop and step 2 comes
    /// before step 4: the stop is for one sign-in of a person, and a
    /// session that notes nothing of the home's file (a command's run)
    /// goes on holding the given token when a person signs in anew. Its
    /// next refused read is to be renewed for, not sent once more with a
    /// token the node refused already.
    no_verdict: bool,
    /// A RENEWAL OF THIS PROCESS'S DID NOT HELP ([`Stop`]). None: none
    /// did, or what it stopped was lifted.
    stop: Option<Stop>,
    /// How many stops were set here: each has its number ([`Stop`]).
    stops: u64,
    /// A SIGN-IN IS BEING MADE for this holder, begun by one of its
    /// drivers: whatever else is refused meanwhile, of any driver, waits
    /// for that one ([`Shared::road`], step 5). Over when the sign-in has
    /// its answer ([`keep_and_tell`]), which whatever makes it owes
    /// ([`Owed`]).
    signing: bool,
    /// How many sign-ins were begun here: EACH HAS ITS NUMBER, from 1, and
    /// the one being made is the last begun. What waits for a sign-in
    /// waits for it by its number ([`Renewal`]), and the sign-in's answer
    /// carries it ([`keep_and_tell`]): a driver's loop takes an answer
    /// only for what waits for that sign-in ([`Driver::renewed`]).
    sign_ins: u64,
    /// HOW THE LAST SIGN-IN THAT HAS ITS ANSWER ENDED ([`keep_and_tell`]):
    /// the node gave a token, or it gave none (it refused the sign-in, or
    /// the sign-in could not be made). None: no sign-in begun here has
    /// its answer. What a carry is told of the side it opened
    /// ([`last_sign_in`]).
    last_gave_a_token: Option<bool>,
    /// THE DRIVERS ON THIS HOLDER that the node ever refused something,
    /// each by the channel its loop reads: who is told a sign-in's answer
    /// ([`keep_and_tell`]). A driver that ended is dropped at the next telling.
    drivers: Vec<tokio::sync::mpsc::UnboundedSender<Msg>>,
}

/// THE STOP a renewal that did not help sets ([`Driver::did_not_help`]):
/// while a session is the sign-in it stands for ([`Shared::stands_for`]),
/// this process makes no sign-in for it.
struct Stop {
    /// The sign-in it stands for ([`Driver::own_sign_in`]): a person's new
    /// sign-in is another, by its number.
    which: Option<WhichSignIn>,
    /// Its number among the stops set at this holder. Each driver leads
    /// its own terminals to the sign-in once for it ([`Renewal::led`]).
    number: u64,
}

/// WHAT BECOMES OF A REFUSAL, as far as what is kept at the holder says
/// ([`Shared::road`]).
#[derive(Debug, PartialEq)]
enum Road {
    /// It is sent again with the token held, and nothing is signed.
    Again,
    /// The stop stands and nothing is left to try: told at once.
    Stopped,
    /// A connection closed for the given token before its verdict: the
    /// close is the verdict.
    Verdict,
    /// A sign-in is being made: it waits for that one, by its number.
    Waits(u64),
    /// Nothing is left but a sign-in, and none is being made: the number
    /// that sign-in has (once it is begun).
    SignIn(u64),
}

impl Shared {
    /// Whether the stop stands for a session that is the sign-in `which`
    /// ([`Driver::own_sign_in`]). Not for good: a refused read that is
    /// answered on its send again lifts it ([`Driver::read_answered`]),
    /// and a person's new sign-in is another number. NOT LIFTED BY ANOTHER
    /// TOKEN HELD: the stop is for the sign-in.
    fn stands_for(&self, which: &Option<WhichSignIn>) -> bool {
        match &self.stop {
            Some(stop) => stop.which == *which,
            None => false,
        }
    }

    /// THE ROAD OF A REFUSAL, steps 2 to 5 of [`Driver::not_taken`], in
    /// one look under the holder's lock. `held`: the token held now.
    /// `refused`: what was refused, and whose. Its driver is on the
    /// holder's list from here on. `begins`: where nothing is left but a
    /// sign-in and none is being made, ONE IS FROM NOW ON, and it is that
    /// driver's to make, under the number the road says. (The number
    /// decides nothing here: it is handed out, and no step reads it.)
    fn road(&mut self, held: &Option<String>, refused: &Refused, begins: bool) -> Road {
        let Refused {
            driver,
            which,
            carried,
            with_the_files,
            hello,
        } = *refused;
        if !self.drivers.iter().any(|known| known.same_channel(driver)) {
            self.drivers.push(driver.clone());
        }
        if self.stands_for(which) {
            let untried = held.is_some() && held != carried && *held != self.given;
            return match untried && !with_the_files {
                true => Road::Again,
                false => Road::Stopped,
            };
        }
        let another = held.is_some() && held != carried;
        let own = *held == self.given;
        if another && (own || !with_the_files) {
            return Road::Again;
        }
        if self.no_verdict && own {
            // A CONNECTION IS NOT MADE ONCE MORE WITH A TOKEN THE NODE
            // CLOSED ONE FOR: a 4401 is the node's word on that token and
            // on nothing else. The verdict, at once.
            return match hello {
                true => Road::Verdict,
                false => Road::Again,
            };
        }
        if self.signing {
            return Road::Waits(self.sign_ins);
        }
        let number = self.sign_ins + 1;
        if begins {
            self.signing = true;
            self.sign_ins = number;
        }
        Road::SignIn(number)
    }
}

/// A REFUSAL, as [`Shared::road`] looks at it.
#[derive(Clone, Copy)]
struct Refused<'a> {
    /// The refused driver's own channel: what its loop reads.
    driver: &'a tokio::sync::mpsc::UnboundedSender<Msg>,
    /// The sign-in that driver's session is ([`Driver::own_sign_in`]).
    which: &'a Option<WhichSignIn>,
    /// As [`Driver::not_taken`] has them.
    carried: &'a Option<String>,
    with_the_files: bool,
    /// What was refused is the event socket's connection.
    hello: bool,
}

/// A SIGN-IN A RENEWAL MADE HAS THE NODE'S ANSWER: KEPT AT THE HOLDER AND
/// TOLD TO EVERY DRIVER ON IT ([`Msg::Renewed`]), as one step under the
/// holder's lock. Whatever made the sign-in does this (its thread, a
/// guest's task), not the driver that began it: that driver may have ended
/// meanwhile (a carry's side that was closed), and what the others wait
/// for is still told. A token: the holder has it from now on, it is the
/// token given, and there is no verdict on it yet. A driver whose loop is
/// gone is dropped from the list here. `number`: the sign-in's own, which
/// its answer carries to every driver. And how it ended is kept, for
/// whoever asks after the drivers are gone ([`last_sign_in`]).
fn keep_and_tell(holder: &Held, number: u64, outcome: Renewed) {
    holder.renewal(|held, shared| {
        shared.signing = false;
        shared.last_gave_a_token = Some(matches!(outcome, Renewed::Token(_)));
        if let Renewed::Token(token) = &outcome {
            *held = Some(token.clone());
            shared.given = Some(token.clone());
            shared.no_verdict = true;
        }
        shared
            .drivers
            .retain(|driver| driver.send(Msg::Renewed(number, outcome.clone())).is_ok());
    })
}

/// HOW THE SIGN-INS MADE AT ONE HOLDER STAND ([`last_sign_in`]): what a
/// carry is told of the side it opened on another network, when that
/// side's driver is gone (`across.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LastSignIn {
    /// No sign-in made there has its answer yet: none was begun, or one
    /// is still being made.
    None,
    /// The last was made, and nothing that went with the token it gave
    /// was refused for the sign-in since.
    Made,
    /// IT CAME TO NOTHING, by one of three: the last could not be made;
    /// the node refused it (the key is not the account's); or it was made
    /// and the node then refused the token it gave (the stop that sets
    /// stands: [`Stop`]).
    CameToNothing,
}

/// How the sign-ins made at `holder` stand now ([`LastSignIn`]), in one
/// look under its lock. The holder says it whoever made them, and after
/// every driver on it ended: a carry asks with a handle it took before
/// its side made a request.
pub(crate) fn last_sign_in(holder: &Held) -> LastSignIn {
    holder.renewal(|_, shared| match (shared.last_gave_a_token, &shared.stop) {
        (None, _) => LastSignIn::None,
        (Some(true), None) => LastSignIn::Made,
        (Some(false), _) | (Some(true), Some(_)) => LastSignIn::CameToNothing,
    })
}

/// THE ANSWER A SIGN-IN'S MAKER OWES THE HOLDER, in the maker's hands: made
/// when the sign-in is begun, BEFORE its thread or its task is
/// ([`Driver::renew`]), and told once, with what became of the sign-in
/// ([`keep_and_tell`]). DROPPED UNTOLD, IT TELLS "COULD NOT BE MADE"
/// ITSELF: the maker's thread ended by a panic, its task was dropped with
/// its runtime before it told, or the thread was never made. So no
/// sign-in stays "being made" at the holder with nothing making it, and
/// what waits for it, a driver's own thread among it
/// ([`Driver::file_told`]), is told as for any sign-in that could not be
/// made ([`Driver::renewed`]).
struct Owed {
    holder: Held,
    /// The sign-in's number at the holder.
    number: u64,
    told: bool,
}

/// What is told of a sign-in whose maker ended without its answer
/// ([`Owed`]), for whoever develops.
const ENDED_UNTOLD: &str = "whatever made the sign-in ended without its answer";

impl Owed {
    /// For the sign-in `number` that was just begun at `holder`.
    fn of(holder: Held, number: u64) -> Owed {
        Owed {
            holder,
            number,
            told: false,
        }
    }

    /// The sign-in has its answer: kept and told.
    fn tell(mut self, outcome: Renewed) {
        self.told = true;
        keep_and_tell(&self.holder, self.number, outcome)
    }
}

impl Drop for Owed {
    fn drop(&mut self) {
        if !self.told {
            let not_made = Renewed::NotMade(ENDED_UNTOLD.to_string());
            keep_and_tell(&self.holder, self.number, not_made)
        }
    }
}

/// WHAT THE NODE REFUSED FOR THE SIGN-IN, kept as it was sent, to be sent
/// again as it was.
enum Sent {
    /// A plugin's read of its own service, or the host's read of what
    /// accounts are called for it: the plugin's call, which is made
    /// again.
    Read(HostCall),
    /// A transaction, AS IT WAS SIGNED: the same bytes are pushed again.
    /// And the node's words for not trying it, which its plugin is told
    /// where there is no sign-in to renew for it.
    Push(Signed, String),
    /// A query on the event socket: its subscription's number, the
    /// broker's number of the plugin's call it answers, and the command
    /// that asked it, which the socket is given again.
    Query {
        sub: u32,
        call: u64,
        command: events::Command,
    },
    /// The event socket's connection, by its first message, which says who
    /// is asking: the node closed it 4401. Sent again is connected again.
    Hello,
}

/// HOW A DRIVER WOULD MAKE THE SIGN-IN a refusal comes to
/// ([`Driver::renew`]).
enum By {
    /// With the account's key, which is open in the vault: the key's name
    /// there, and the account.
    TheKey(String, AccountNumber),
    /// Nobody is signed in, and what the node closed is the event
    /// socket's connection: one new guest's token.
    AGuest,
}

/// WHY A DRIVER MAKES NO SIGN-IN for what the node refused
/// ([`Driver::way`]).
enum NoWay {
    /// Nobody is signed in, the request carried no token, or the session
    /// names no key: there is no sign-in of the home's to renew.
    Nothing,
    /// The key is locked: nothing is signed, and nobody is asked.
    Locked,
}

/// AN APP'S FILE WAS NOT FETCHED, AND ITS ROAD ENDED IN THE SIGN-IN
/// ([`Driver::fetched`]): the session is over, the stop stands, the key is
/// locked, the sign-in was refused or could not be made, or the token it
/// gave was refused too. It reads as THE PLAIN SENTENCE its person is to
/// read (a notice on the screen, a command's error line): that the network
/// no longer takes the sign-in ([`SIGN_IN_NOT_TAKEN`]), or that the key was
/// replaced ([`super::KEY_WAS_REPLACED`]). The open of a transfer's side on
/// another network goes by the type alone
/// ([`crate::across::begun_there`]): it says a sentence of its own, and
/// keeps this one among the details (`psicl send --details`; a carry's are
/// logged for whoever develops). Never the site's bare status, and no
/// plugin's `kind` in front: no plugin is told this.
#[derive(Debug)]
pub struct EndedInTheSignIn(&'static str);

impl std::fmt::Display for EndedInTheSignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for EndedInTheSignIn {}

/// An app's file whose road ended in the sign-in, with `sentence` for its
/// person ([`EndedInTheSignIn`]).
fn ended_with<T>(sentence: &'static str) -> Result<T> {
    Err(EndedInTheSignIn(sentence).into())
}

/// WHAT A HOME SCREEN'S LIST HANDS THE OPEN IT WAS MADE FOR, OF THE TRIAL
/// OF THE SESSION'S KEY ([`Driver::with_a_view`], [`Driver::check_key`]).
/// A terminal that opens asks the node whether it still takes the key: a
/// whole sign-in. Where a file of that open's own list was refused for
/// the sign-in, THIS DRIVER'S OWN FETCH BEGAN the sign-in it came to, and
/// THE NODE TOOK OR REFUSED IT, the node has just answered that question,
/// to a sign-in the same key signed, and what a trial would do is done:
/// the token is the session's, or the terminals are told that the key
/// was replaced. That sign-in is the trial of that open, which makes
/// none.
///
/// IT IS A VALUE, handed from the list to its open and kept nowhere: a
/// sign-in made at another time answers no open's trial. NOT ANSWERED BY
/// a sign-in that could not be made (no word of the node's), nor by one
/// the fetch only waited for (nothing here says whose key signed it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyTrial {
    /// The open makes its trial.
    Due,
    /// The node answered it while the list was made: the open makes none.
    Answered,
}

impl KeyTrial {
    /// Answered, where either is.
    fn or(self, other: KeyTrial) -> KeyTrial {
        match self {
            KeyTrial::Due => other,
            KeyTrial::Answered => self,
        }
    }
}

/// What the screen says of a guest's event socket that rests: a guest has
/// no sign-in the network could have stopped taking.
const GUESTS_ARE_NOT_TAKEN: &str = "not live: the network is not taking guests now";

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

/// What became of the sign-in a renewal made ([`Msg::Renewed`]): every
/// driver on the token's holder is told the same ([`keep_and_tell`]).
#[derive(Clone)]
pub enum Renewed {
    /// The node gave a token. (It is in the home's session file already,
    /// where that still says this session: [`kept`]; and the holder has
    /// it.)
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

/// How a plugin is told that A TRANSACTION ended in the sign-in: in the
/// `kind` and the `sentence` a read has there (a plugin acts on the kind,
/// and is to act the same), AND THAT NOTHING WAS APPLIED: the node's own
/// word was that it did not try the transaction. (The browser's host has
/// no words for this: it names no block with a push, so no node answers it
/// so. Where it comes to, it is to say this sentence.)
fn untried(kind: &str, sentence: &str) -> anyhow::Error {
    let said = format!("{sentence}; {}", super::NOT_TRIED_FOR_THE_SIGN_IN);
    anyhow!("{}", failure(kind, said))
}

impl Driver {
    /// A PLUGIN'S READ OF ITS OWN SERVICE HAS ITS ANSWER (`query`, `read`,
    /// `read_at`): the word of the read's task to the loop ([`Msg::Read`]).
    /// AND SO HAS THE HOST'S READ OF WHAT ACCOUNTS ARE CALLED, made for a
    /// plugin's `account_of` or `account_names` ([`Msg::Names`]).
    /// `carried`: the token the request went with. `result`: the answer as
    /// the plugin is to have it, or why there is none, as the node client
    /// said it.
    ///
    /// Answered, or refused for a reason that is not the sign-in's: the
    /// plugin has it, in the host's words ([`told_the_plugin`]). A read
    /// that was refused for the sign-in and is ANSWERED on its send again
    /// is the node's word that it takes the token THAT SEND CARRIED:
    ///
    /// - the token this process's sign-in was given: the verdict on it,
    ///   "no verdict yet" is over, and what a renewal that did not help
    ///   stopped is lifted ([`Stop`]);
    /// - a token of the home's file: the node takes a token again, which
    ///   lifts the stop; of the token given it says nothing;
    /// - a token this process was given BEFORE its last renewal (the send
    ///   was at the node all that time): the read's answer and no more.
    ///
    /// An answer to a FIRST send is no word on any token: one without the
    /// node's sign does not say that the token was taken. A send again
    /// that fails otherwise says nothing of the token either, A SERVICE'S
    /// OWN 401 OR 403 AMONG IT: that is the refusal of this read, told
    /// the plugin with its status and the service's words.
    ///
    /// REFUSED BECAUSE OF THE SIGN-IN (the answer came with the node's
    /// sign that the token was passed over, whatever its status, a 200
    /// too, whose body was made for nobody and is not handed on:
    /// [`QueryRefused::of_the_sign_in`]):
    ///
    /// - a read that went out once: the sign-in is renewed and the read
    ///   sent again ([`Driver::not_taken`]);
    /// - a read that was sent again with a token taken from the home's
    ///   file: the same, and this time by this process's own sign-in;
    /// - a read that was sent again with the token this process's own
    ///   sign-in was given: the plugin is told, no second sign-in is made
    ///   for it, and THE RENEWAL DID NOT HELP ([`Driver::did_not_help`]):
    ///   the one that gave the token this send carried.
    ///
    /// The rule itself is [`Driver::answered`]; here the answer ends the
    /// call.
    pub(super) fn read_answered(
        &mut self,
        call: HostCall,
        carried: Option<String>,
        result: Result<Vec<u8>>,
    ) {
        if let Some((call, answer)) = self.answered(call, carried, result) {
            self.done(call.id, Ok(answer))
        }
    }

    /// THE REQUEST FOR A SERVICE'S DOOR, made for a plugin's call that
    /// waited to learn how its service takes a query, HAS ITS ANSWER
    /// ([`Msg::Door`]). It is a request of the host's as a read is, and
    /// goes by a read's rule ([`Driver::answered`]). `carried`: the token
    /// it went with.
    ///
    /// Answered: THE CALL GOES ON WITH THE DOOR IT WAS GIVEN, ONCE, where
    /// its asker still waits for it. Refused because of the sign-in (at
    /// the door: a refusal with the node's sign, `Node::door`): the
    /// sign-in is renewed and the call made again, which asks the door
    /// again with the token held then; refused so once more, the plugin
    /// is told in a read's words and the door is not asked a third time.
    /// A request that failed: told as a read's is.
    pub(super) fn door_answered(
        &mut self,
        call: HostCall,
        carried: Option<String>,
        result: Result<crate::pql::Door>,
    ) {
        if let Some((call, door)) = self.answered(call, carried, result) {
            // Still wanted (its asker may have ended meanwhile)?
            if self.broker.is_open(call.id) {
                self.plugin_asks(call, Some(door));
            }
        }
    }

    /// THE RULE OF [`Driver::read_answered`], for whatever a request the
    /// host made for a plugin's call came to: a read's answer, which ends
    /// the call; or how the call's service takes a query, with which the
    /// call goes on ([`Driver::door_answered`]). ANSWERED: the call and
    /// the answer, for the caller to go on with; what the answer says of
    /// a token is noted here. Otherwise none: the plugin was told, or the
    /// call is with the renewal.
    fn answered<T>(
        &mut self,
        call: HostCall,
        carried: Option<String>,
        result: Result<T>,
    ) -> Option<(HostCall, T)> {
        let again = self.renewal.again.remove(&call.id);
        let error = match result {
            Ok(answer) => {
                self.taken(again, &carried);
                return Some((call, answer));
            }
            Err(error) => error,
        };
        let of_the_sign_in = error
            .downcast_ref::<QueryRefused>()
            .is_some_and(QueryRefused::of_the_sign_in);
        match (of_the_sign_in, again) {
            (false, _) => self.not_answered(&call, told_the_plugin(error)),
            (true, None) => self.not_taken(Sent::Read(call), carried, false),
            (true, Some(Again::TheFiles)) => self.not_taken(Sent::Read(call), carried, true),
            (true, Some(Again::OurOwn)) => {
                self.did_not_help(carried);
                self.not_answered(&call, told_the_plugin(error))
            }
        }
        None
    }

    /// A REQUEST THE HOST MADE FOR A PLUGIN'S CALL ENDS WITH NO ANSWER, and
    /// the plugin is told `why` ([`Driver::done`]). Where the call is a
    /// SUBSCRIPTION (the request was for its service's door), that is a
    /// subscription that came to nothing: ITS QUERY COULD NOT BE MADE
    /// READY, in the rule's words (what that is in the browser host is
    /// said above [`Driver::kept_long`]). Counted ([`Driver::sub_failed`]),
    /// so the app's next ones are held for a moment of the person's in it:
    /// a plugin that subscribes again at once does not have the door asked
    /// for in every turn. ONLY WHERE ITS ASKER STILL WAITS FOR THE CALL: one
    /// its plugin let go of while the door was asked (or whose asker
    /// ended) was let go of before any answer, and that counts nothing
    /// ([`Driver::let_go`]). (What `why` says of the key is the terminals'
    /// all the same: [`Driver::done`].)
    fn not_answered(&mut self, call: &HostCall, why: anyhow::Error) {
        if call.method == "subscribe" && self.broker.is_open(call.id) {
            self.sub_failed(&call.app);
        }
        self.done(call.id, Err(why))
    }

    /// A CALL IS HELD, AND SO NOT SENT ([`Driver::held_now`]). Where the
    /// renewal made it again ([`Driver::send_again`]) it kept, by the
    /// call's number, whose token that send went with ([`Again`]): BUT
    /// NOTHING WENT. That leaves here, AT THE HOLD. The call is made when
    /// a moment passes it on, with the token held THEN, as a first send:
    /// refused for the sign-in, it is renewed for as any first send is
    /// ([`Driver::answered`]), and says nothing of the token the renewal
    /// gave. And a held call that ends unmade (its plugin lets go of it,
    /// its asker ended) leaves nothing behind.
    pub(super) fn held_unsent(&mut self, call: u64) {
        self.renewal.again.remove(&call);
    }

    /// A PUSHED TRANSACTION HAS THE NODE'S ANSWER ([`Msg::Pushed`]).
    /// `carried`: the token the push went with.
    ///
    /// THE NODE DID NOT TRY IT FOR WANT OF A SESSION
    /// ([`PushAnswer::NoSession`]): it does not take that token. This goes
    /// the road of a read refused for the sign-in, with the transaction
    /// kept as it was signed ([`Sent::Push`]):
    ///
    /// - a push that went out once: the sign-in is renewed and the same
    ///   bytes are pushed once more ([`Driver::not_taken`]);
    /// - one pushed again with a token taken from the home's file: the
    ///   same, and this time by this process's own sign-in;
    /// - one pushed again with the token this process's own sign-in was
    ///   given: the plugin is told, nothing more is signed for it, and THE
    ///   RENEWAL DID NOT HELP ([`Driver::did_not_help`]).
    ///
    /// ANYTHING ELSE the node made of it is its plugin's answer
    /// ([`Driver::push_ended`]), AND SAYS NOTHING OF ANY TOKEN: a node
    /// tries a transaction on its signatures, whatever token the request
    /// carries, as soon as its head is at the block the push named. So a
    /// push the node tries on its send again does NOT lift what a renewal
    /// that did not help stopped, and does not end "no verdict yet"; a
    /// read answered on its send again does both
    /// ([`Driver::read_answered`]).
    pub(super) fn push_answered(
        &mut self,
        signed: Signed,
        carried: Option<String>,
        answer: Result<PushAnswer>,
    ) {
        let again = self.renewal.again.remove(&signed.id);
        let said = match answer {
            Ok(PushAnswer::NoSession(said)) => said,
            answer => return self.push_ended(signed, answer),
        };
        let sent = Sent::Push(signed, said);
        match again {
            None => self.not_taken(sent, carried, false),
            Some(Again::TheFiles) => self.not_taken(sent, carried, true),
            Some(Again::OurOwn) => {
                self.did_not_help(carried);
                self.tell_not_taken(sent)
            }
        }
    }

    /// THE NODE ANSWERED WHAT WAS REFUSED FOR THE SIGN-IN AND SENT AGAIN (a
    /// read, or a query on the event socket): its word that it takes the
    /// token THAT SEND CARRIED (`carried`). `again`: whose token the send
    /// went with; none: a first send, which says nothing of any token.
    fn taken(&mut self, again: Option<Again>, carried: &Option<String>) {
        self.node.token.renewal(|_, shared| match again {
            // This process's own, with the token given: the node takes
            // it. The verdict, and the stop is lifted.
            Some(Again::OurOwn) if *carried == shared.given => {
                shared.stop = None;
                shared.no_verdict = false;
            }
            // Its own, with a token given BEFORE the last renewal: no word
            // on the token given since.
            Some(Again::OurOwn) => {}
            // A token of the home's file: the node takes a token again,
            // which lifts the stop. No verdict on the given one: the send
            // did not carry it.
            Some(Again::TheFiles) => shared.stop = None,
            // A first send: nothing of any token.
            None => {}
        })
    }

    /// A QUERY ON THE EVENT SOCKET WAS ANSWERED 401: the node does not
    /// take the token the query's message named (`carried`). By the status
    /// alone (a message of the socket has no header for the node's sign):
    /// a service's own 401 to a query there is read the same way. NOT SO
    /// AT A READ, where only the node's sign is the sign-in's
    /// ([`QueryRefused::of_the_sign_in`]). This goes the road of a read
    /// refused for the sign-in,
    /// with the subscription kept as it was asked for ([`Sent::Query`]):
    ///
    /// - a query asked once: the sign-in is renewed and the query asked
    ///   again ([`Driver::not_taken`]);
    /// - one asked again with a token taken from the home's file: the
    ///   same, and this time by this process's own sign-in;
    /// - one asked again with the token this process's own sign-in was
    ///   given: its plugin is told, nothing more is signed for it, and THE
    ///   RENEWAL DID NOT HELP ([`Driver::did_not_help`]).
    pub(super) fn query_not_taken(
        &mut self,
        sub: u32,
        call: u64,
        command: events::Command,
        carried: Option<String>,
    ) {
        let sent = Sent::Query { sub, call, command };
        match self.renewal.again.remove(&call) {
            None => self.not_taken(sent, carried, false),
            Some(Again::TheFiles) => self.not_taken(sent, carried, true),
            Some(Again::OurOwn) => {
                self.did_not_help(carried);
                self.tell_not_taken(sent)
            }
        }
    }

    /// A QUERY ON THE EVENT SOCKET HAS AN ANSWER THAT IS NOT THE SIGN-IN'S
    /// (any status but 401). Where the query was asked again for the
    /// sign-in and is ANSWERED now (`answered`: 200), that is the node's
    /// word on the token the ask carried, as a read's is
    /// ([`Driver::taken`]); any other status says nothing of a token.
    pub(super) fn query_answered(&mut self, call: u64, answered: bool, carried: &Option<String>) {
        let again = self.renewal.again.remove(&call);
        if answered {
            self.taken(again, carried);
        }
    }

    /// THE NODE CLOSED THE EVENT SOCKET'S CONNECTION WITH 4401: it does not
    /// take the token it held that connection to (`carried`: the last the
    /// connection named that the node took, `events.rs`).
    /// The socket waits for this driver's word and presents that token no
    /// more ([`Renewal::closed`]). This goes the road of a read refused for
    /// the sign-in, with the connection in the read's place
    /// ([`Sent::Hello`]):
    ///
    /// - a connection the socket made by itself: [`Driver::not_taken`];
    /// - one made at this driver's word with a token of the home's file:
    ///   the same, and this time by this process's own sign-in;
    /// - one made at this driver's word with the token this process's own
    ///   sign-in was given: THE RENEWAL DID NOT HELP
    ///   ([`Driver::did_not_help`]), and the socket rests
    ///   ([`Driver::ended`]).
    pub(super) fn hello_not_taken(&mut self, carried: Option<String>) {
        self.renewal.closed = carried.clone();
        match self.renewal.hello.take() {
            None => self.not_taken(Sent::Hello, carried, false),
            Some(Again::TheFiles) => self.not_taken(Sent::Hello, carried, true),
            Some(Again::OurOwn) => {
                self.did_not_help(carried);
                self.tell_not_taken(Sent::Hello)
            }
        }
    }

    /// A CONNECTION MADE AT THIS DRIVER'S WORD HAS THE NODE'S FIRST MESSAGE:
    /// a send again that is answered, and so the node's word that it takes
    /// the token that connection's first message named (`carried`), as a
    /// read's answer is ([`Driver::taken`]).
    pub(super) fn hello_taken(&mut self, carried: &Option<String>) {
        let again = self.renewal.hello.take();
        self.taken(again, carried);
    }

    /// A PLUGIN SUBSCRIBED WHILE THE EVENT SOCKET IS CLOSED FOR THE SIGN-IN.
    /// No clock ever moves such a socket; this does, and it is called at
    /// EACH of these:
    ///   - a subscription to a service's query is given the socket
    ///     ([`Driver::asks_the_socket`]): one that is held, at the moment
    ///     that passes it on ([`Driver::pass_on`]); any other, when it is
    ///     made;
    ///   - A SUBSCRIPTION TO THE CHAIN'S HEAD IS MADE: that one is never
    ///     held, and nothing is sent for it, but it wants the socket.
    /// The road is gone again, WITHOUT A CONNECTION,
    /// and only a road that ends in another token connects. Under the stop,
    /// and with the key still locked, that is told at once and nothing is
    /// signed. And so it is WHERE A SIGN-IN OF THE ACCOUNT'S THAT THE
    /// CONNECTION WAITED FOR COULD NOT BE MADE: no subscription begins
    /// another, until a moment of the person's after the wait
    /// ([`Driver::stopped_for_the_socket`]); after that one is tried.
    pub(super) fn asked_while_closed(&mut self) {
        if let Some(closed) = self.renewal.closed.clone() {
            self.not_taken(Sent::Hello, Some(closed), false)
        }
    }

    /// Whether THE EVENT SOCKET IS CLOSED FOR THE SIGN-IN, waiting for
    /// this driver's word ([`Renewal::closed`]), AND A SIGN-IN IS BEING
    /// MADE for this holder: that word comes of it, or the end of every
    /// subscription that waits ([`Driver::ended`]).
    pub(super) fn signs_in_for_the_socket(&self) -> bool {
        self.renewal.closed.is_some() && self.node.token.renewal(|_, shared| shared.signing)
    }

    /// THE SESSION HOLDS ANOTHER TOKEN NOW (this driver just set the
    /// holder, or was told that a sign-in gave it one). An event socket
    /// that is closed for the token it named connects with this one, at
    /// once: only a socket that is closed is told to connect
    /// ([`Driver::send_again`]).
    pub(super) fn holds_another_token(&mut self) {
        if self.node.token.get() != self.renewal.closed {
            self.send_again(Sent::Hello)
        }
    }

    /// THE SIGN-IN IS MADE (step 8 of [`Driver::not_taken`]): begun here,
    /// and its answer is kept at the holder and told to every driver on it
    /// by whatever makes it, which owes it ([`Owed`]). `which`: the sign-in
    /// this session is, for the file it is kept in ([`kept`]). `number`:
    /// this sign-in's at the holder, as the look that began it said.
    ///
    /// WITH THE ACCOUNT'S KEY: on a thread of its own.
    ///
    /// A GUEST'S CONNECTION WAS CLOSED 4401 (nobody is signed in, and its
    /// first message named a guest's token): ONE new guest's token is
    /// asked of the node, as nobody, with a key made for the occasion. No
    /// vault, nobody is asked and nobody is led anywhere. Its answer comes
    /// as a sign-in's does ([`Driver::renewed`]), and the bound is a
    /// renewal's: a connection the node closes for the token it gave ends
    /// in the stop, and no further guest's token is asked for.
    fn renew(&mut self, by: By, which: Option<WhichSignIn>, number: u64) {
        // (The sign-in is made as nobody: the token the node no longer
        // takes is not sent with it, and the session's holder is as it is
        // until the node gives another.)
        let node = self.node.as_nobody();
        // (Before the task or the thread is made: [`Owed`].)
        let owed = Owed::of(self.node.token.clone(), number);
        let (key, user) = match by {
            By::TheKey(key, user) => (key, user),
            By::AGuest => {
                tokio::spawn(async move {
                    let outcome = match node.guest_login().await {
                        Ok(token) => Renewed::Token(token),
                        Err(error) => Renewed::NotMade(format!("{error:#}")),
                    };
                    owed.tell(outcome);
                });
                return;
            }
        };
        let (vault, account, chain, file) = (
            self.vault.clone(),
            self.user.clone(),
            self.chain.clone(),
            self.kept_in(),
        );
        // (On a thread of its own: a broker is not sent between threads.
        // And the token is written from there, not from the loop: whoever
        // writes the home's session tells the home's broker processes, this
        // one among them, and waits for them a bounded time.)
        std::thread::spawn(move || {
            let outcome = sign_in_again(&node, &vault, user, &account, &chain, &key);
            if let Renewed::Token(token) = &outcome {
                kept(&file, which.as_ref(), token);
            }
            owed.tell(outcome);
        });
    }

    /// WHAT WAS REFUSED WAITS FOR THE SIGN-IN `number`, with whatever of
    /// this driver's waits already, for that one or for another.
    fn waits(&mut self, number: u64, sent: Sent) {
        self.renewal.waiting.push((number, sent))
    }

    /// THE SIGN-IN WHOSE ANSWER THIS DRIVER'S LOOP HAS NOT READ YET, where
    /// something of its own waits and none is being made: the number of
    /// the last thing that waits. (That sign-in has ended, and its answer
    /// was told to every driver on the holder's list, this one among
    /// them.) None: nothing of this driver's waits.
    fn unread(&self) -> Option<u64> {
        self.renewal.waiting.last().map(|(number, _)| *number)
    }

    /// THE NODE DID NOT TAKE THE TOKEN a read went with (`carried`), or a
    /// transaction, or a query on the event socket, or the one the event
    /// socket's connection named (`sent`: which, as it was sent).
    /// `with_the_files`: the read was sent again already, with a token
    /// taken from the home's file, and that is the one refused now.
    ///
    /// In this order. STEPS 2 TO 5 ARE ONE LOOK AT THE TOKEN'S HOLDER, under
    /// its lock ([`Shared::road`]): what they go by is every driver's on
    /// that holder. WHERE IT COMES TO A SIGN-IN THE LOOK IS MADE TWICE:
    /// once to find that one is needed, and, when this driver knows how it
    /// would make it (steps 6 and 7; the vault is asked meanwhile), once
    /// more, which begins it. The second look is the whole road again, so
    /// what another driver did in between is seen, and of two drivers
    /// refused at one moment one begins and the other waits.
    ///
    /// 1. The home's session file is looked at, as before a transaction
    ///    reaches the key: for a session another process ended nothing is
    ///    signed ([`Driver::look_at_session`]).
    /// 2. A renewal of this process's did not help for this sign-in
    ///    ([`Shared::stands_for`]): NO SIGN-IN IS MADE. Where this client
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
    ///    THE SOCKET'S CONNECTION IS NOT MADE ONCE MORE: its close is the
    ///    verdict, refused, at once.
    /// 5. A sign-in is being made, by this driver or by another on the
    ///    holder: the read waits for it with the others, by that
    ///    sign-in's number ([`Driver::waits`]). AND SO WHERE ONE HAS ENDED
    ///    AND THIS DRIVER'S LOOP HAS NOT READ ITS ANSWER YET (something of
    ///    its own still waits for it: [`Driver::unread`]): the read waits
    ///    for that answer with it, and nothing is signed for it.
    /// 6. Nobody is signed in (the token was a guest's, or there was none),
    ///    or the session names no key: there is nothing to renew
    ///    ([`Driver::nothing_to_renew`]). Only A GUEST'S CONNECTION has a
    ///    road of its own here: one new guest's token ([`By::AGuest`]).
    /// 7. The key is locked: nothing is signed and nobody is asked; the
    ///    terminals lead to the sign-in ([`Driver::sign_in_ended`]).
    /// 8. Otherwise the sign-in is made ([`Driver::renew`]); the read
    ///    waits for it, by its number, and its answer comes as a message
    ///    that carries the number ([`Driver::renewed`]).
    ///
    /// ONE END, BETWEEN STEPS 5 AND 6, IS THE SOCKET'S CONNECTION'S ALONE:
    /// a sign-in of the account's that it waited for could not be made,
    /// and no moment of the person's came after the wait since
    /// ([`Driver::stopped_for_the_socket`]). NO SIGN-IN IS BEGUN: what the
    /// closed connection left unanswered is told, at once, and nobody is
    /// led anywhere.
    fn not_taken(&mut self, sent: Sent, carried: Option<String>, with_the_files: bool) {
        if self.look_at_session() {
            return self.tell_not_taken(sent);
        }
        let (which, holder, own) = (self.own_sign_in(), self.node.token.clone(), self.tx.clone());
        let refused = Refused {
            driver: &own,
            which: &which,
            carried: &carried,
            with_the_files,
            hello: matches!(sent, Sent::Hello),
        };
        let road = |begins| holder.renewal(|held, shared| shared.road(held, &refused, begins));
        // How this driver would make the sign-in, once it is known that it
        // comes to one.
        let mut by = None;
        loop {
            match road(by.is_some()) {
                Road::Again => return self.send_again(sent),
                Road::Stopped => {
                    self.lead_once();
                    return self.tell_not_taken(sent);
                }
                Road::Verdict => {
                    self.did_not_help(carried);
                    return self.tell_not_taken(sent);
                }
                Road::Waits(number) => return self.waits(number, sent),
                Road::SignIn(number) => match (by.take(), self.unread()) {
                    (Some(by), _) => {
                        self.waits(number, sent);
                        return self.renew(by, which, number);
                    }
                    // A sign-in ended, and this driver's loop has not read
                    // its answer yet: this waits for that answer too.
                    (None, Some(unread)) => return self.waits(unread, sent),
                    // The connection waited for a sign-in that could not
                    // be made, and no moment came after the wait: none is
                    // begun.
                    (None, None) if refused.hello && self.stopped_for_the_socket() => {
                        return self.tell_not_taken(sent)
                    }
                    (None, None) if refused.hello && self.user.is_empty() => by = Some(By::AGuest),
                    (None, None) => match self.way(&carried) {
                        Ok(way) => by = Some(way),
                        Err(NoWay::Nothing) => return self.nothing_to_renew(sent),
                        Err(NoWay::Locked) => {
                            self.sign_in_ended();
                            return self.tell_not_taken(sent);
                        }
                    },
                },
            }
        }
    }

    /// Whether A SIGN-IN OF THE ACCOUNT'S THAT THIS DRIVER'S EVENT SOCKET
    /// WAITED FOR COULD NOT BE MADE, AND NO MOMENT OF THE PERSON'S CAME
    /// AFTER THE WAIT SINCE. Then a subscription begins no sign-in for the
    /// socket ([`Driver::not_taken`]).
    ///
    /// IT IS KEPT AS AN APP'S SUBSCRIPTIONS THAT CAME TO NOTHING ARE, in
    /// the same record under a name of its own
    /// ([`super::THE_SOCKETS_SIGN_IN`]), and by the same three steps: one
    /// that could not be made is counted ([`Driver::sub_failed`], in
    /// [`Driver::renewed`]); while the record is not passed on, this says
    /// yes ([`Driver::held_now`]); and a moment of any view that comes
    /// not sooner than the wait passes it on ([`Driver::pass_on`], first
    /// in [`Driver::moment`]). So the wait is that one's: 2 s after one,
    /// doubling with each further one that could not be made, a minute at
    /// most. NO CLOCK ENDS IT, and the moment begins nothing.
    ///
    /// THE SOCKET'S ALONE, AND AN ACCOUNT'S ALONE: a read or a transaction
    /// refused for the sign-in goes its road as before, and so does a
    /// guest's connection. THE RECORD LEAVES where the socket is told to
    /// connect ([`Driver::send_again`]): the session came to hold another
    /// token, and the next that cannot be made is the first again.
    fn stopped_for_the_socket(&self) -> bool {
        self.held_now(super::THE_SOCKETS_SIGN_IN, &Default::default())
    }

    /// HOW THIS DRIVER WOULD MAKE THE SIGN-IN for what the node refused
    /// with `carried` (steps 6 and 7 of [`Driver::not_taken`]), or why it
    /// makes none ([`NoWay`]). The vault is asked whether the key is open,
    /// and nothing else: nobody is asked a passphrase.
    fn way(&self, carried: &Option<String>) -> std::result::Result<By, NoWay> {
        let (Some(key), Some(_), false, Ok(user)) = (
            self.key.clone(),
            carried,
            self.user.is_empty(),
            AccountNumber::from_exact(&self.user),
        ) else {
            return Err(NoWay::Nothing);
        };
        match self.vault.is_unlocked(&key) {
            true => Ok(By::TheKey(key, user)),
            false => Err(NoWay::Locked),
        }
    }

    /// THE SIGN-IN `number` HAS ITS ANSWER ([`Msg::Renewed`]: this
    /// driver's own, or another's on the same holder), and the reads of
    /// this driver's that waited FOR THAT SIGN-IN have theirs. WHAT WAITS
    /// FOR ANOTHER SIGN-IN IS LEFT, for that one's answer: a driver that
    /// began a sign-in of its own before its loop read another driver's
    /// "could not be made" is not told that for what waits for its own.
    /// (The token at the holder, and the wake of a socket that rests, are
    /// any sign-in's: they do not go by what waits.)
    ///
    /// - a token: the holder has it already, with all that is kept of it
    ///   there ([`keep_and_tell`]). Each read is sent again, for the last
    ///   time, and an event socket of this driver's that is closed for
    ///   another token connects ([`Driver::holds_another_token`]);
    /// - refused: each plugin is told that the account's key was replaced
    ///   ([`super::KEY_WAS_REPLACED`]), which leads the terminals to the
    ///   sign-in ([`Driver::done`]);
    /// - not made: each plugin is told that the network no longer takes
    ///   the sign-in. The next refused read tries again. Where this
    ///   driver's event socket waited for it, and somebody is signed in,
    ///   it is counted for the socket, ONCE FOR THE SIGN-IN however many
    ///   subscriptions waited for it
    ///   ([`Driver::stopped_for_the_socket`]): a subscription begins no
    ///   further sign-in for it until a moment of the person's after the
    ///   wait.
    pub(super) fn renewed(&mut self, number: u64, outcome: Renewed) {
        let (waiting, left) = std::mem::take(&mut self.renewal.waiting)
            .into_iter()
            .partition(|(of, _)| *of == number);
        self.renewal.waiting = left;
        match outcome {
            Renewed::Token(_) => {
                for (_, sent) in waiting {
                    self.send_again(sent);
                }
                self.holds_another_token();
            }
            Renewed::Refused => {
                for (_, sent) in waiting {
                    let replaced = match &sent {
                        Sent::Read(_) | Sent::Query { .. } | Sent::Hello => {
                            anyhow!("{}", failure(kind::KEY_REPLACED, super::KEY_WAS_REPLACED))
                        }
                        Sent::Push(..) => untried(kind::KEY_REPLACED, super::KEY_WAS_REPLACED),
                    };
                    self.ended(sent, replaced);
                }
            }
            Renewed::NotMade(why) => {
                crate::dev_log(&format!(
                    "{}: the sign-in the network no longer takes was not renewed: {why}",
                    self.user
                ));
                // ONE SIGN-IN THAT COULD NOT BE MADE IS COUNTED ONCE for the
                // socket, however many subscriptions waited for it: each
                // one that wanted the socket while it was made waits here.
                // (Not a guest's connection: no key signs for a guest's
                // token, and its road is as it was.)
                let for_the_socket = waiting.iter().any(|(_, sent)| matches!(sent, Sent::Hello));
                if for_the_socket && !self.user.is_empty() {
                    self.sub_failed(super::THE_SOCKETS_SIGN_IN);
                }
                for (_, sent) in waiting {
                    self.tell_not_taken(sent);
                }
            }
        }
    }

    /// A read is made again, as the plugin made it, with the token this
    /// client holds now; a transaction is pushed again, the bytes that
    /// were signed, with that token ([`Driver::push_signed`]); a query on
    /// the event socket is asked again there, under its number, and names
    /// that token (`events.rs`). Whose token that is, is kept with the
    /// number of the plugin's call ([`Again`]): what becomes of a refusal
    /// of this send goes by it ([`Driver::read_answered`],
    /// [`Driver::push_answered`], [`Driver::query_not_taken`]).
    fn send_again(&mut self, sent: Sent) {
        let holder = &self.node.token;
        let own = holder.renewal(|held, shared| held.is_some() && *held == shared.given);
        let how = match own {
            true => Again::OurOwn,
            false => Again::TheFiles,
        };
        match sent {
            Sent::Read(call) => {
                self.renewal.again.insert(call.id, how);
                self.host_call(call)
            }
            Sent::Push(signed, _) => {
                self.renewal.again.insert(signed.id, how);
                crate::dev_log(&format!(
                    "transaction {}: pushed once more, as it was signed: the node did not take the sign-in it went with",
                    super::hex_of(&signed.txid)
                ));
                self.push_signed(signed)
            }
            Sent::Query { sub, call, command } => {
                // Its plugin let go of the subscription while the sign-in
                // was made: nothing is asked for it.
                if !self.subs.contains_key(&sub) {
                    return;
                }
                self.renewal.again.insert(call, how);
                let _ = self.events_socket().send(command);
            }
            // Only a socket that is closed is told to connect: whatever saw
            // the other token first told it, and its connection may have
            // had the node's answer since. (And what was counted of
            // sign-ins for it that could not be made leaves:
            // [`Driver::stopped_for_the_socket`].)
            Sent::Hello => {
                if self.renewal.closed.take().is_some() {
                    self.renewal.hello = Some(how);
                    self.failed_subs.remove(super::THE_SOCKETS_SIGN_IN);
                    let _ = self.events_socket().send(events::Command::Connect);
                }
            }
        }
    }

    /// The plugin is told that the network no longer takes the sign-in
    /// what it sent went with: a read, and a query on the event socket, in
    /// the browser host's words ([`not_taken`]); a transaction in the same
    /// kind and words, and that nothing was applied ([`untried`]).
    fn tell_not_taken(&mut self, sent: Sent) {
        let why = match &sent {
            Sent::Read(_) | Sent::Query { .. } | Sent::Hello => not_taken(),
            Sent::Push(..) => untried(kind::NOT_SIGNED_IN, crate::node::SIGN_IN_NOT_TAKEN),
        };
        self.ended(sent, why)
    }

    /// THERE IS NO SIGN-IN TO RENEW for what the node refused: nobody is
    /// signed in, the request carried no token, or the session names no
    /// key. A read, and a query on the event socket: `not-signed-in`, as a
    /// read before. A transaction: as every "not tried" is told, in the
    /// node's own words ([`Driver::push_ended`]): no sign-in of this
    /// session's ended.
    fn nothing_to_renew(&mut self, sent: Sent) {
        match sent {
            Sent::Read(_) | Sent::Query { .. } | Sent::Hello => self.tell_not_taken(sent),
            Sent::Push(signed, said) => self.push_ended(signed, Ok(PushAnswer::NoSession(said))),
        }
    }

    /// WHAT WAS SENT ENDS HERE, and its plugin is told `why`. A
    /// transaction's end is told as every end of one is
    /// ([`Driver::transaction_ended`]): where it was sent in the
    /// background, its person is told there, once.
    /// A QUERY ON THE EVENT SOCKET: its subscription is over, as one the
    /// node refused is: the socket is told to let go of it, and the app's
    /// next subscriptions are held for a moment of the person's in it
    /// ([`Driver::held_now`]). Where its plugin let go of it meanwhile,
    /// all that was done then and nobody holds the call: what `why` says
    /// of the key is the terminals' all the same, as at a read
    /// ([`Driver::done`]).
    /// A READ: the call is over; and where the call is a subscription
    /// whose door was asked, so is that subscription
    /// ([`Driver::not_answered`]).
    fn ended(&mut self, sent: Sent, why: anyhow::Error) {
        match sent {
            Sent::Read(call) => self.not_answered(&call, why),
            // (The node did not try it: for the command that runs it is
            // known not to be applied, [`Driver::known`].)
            Sent::Push(signed, _) => {
                self.sent_meanwhile.ended(signed.id, None, false);
                self.transaction_ended(signed.id, Err(why))
            }
            Sent::Query { sub, call, .. } => {
                if let Some(entry) = self.subs.remove(&sub) {
                    if let Some(socket) = &self.socket {
                        let _ = socket.send(events::Command::Unsubscribe { sub });
                    }
                    self.sub_failed(&entry.app);
                }
                self.done(call, Err(why))
            }
            // THE EVENT SOCKET RESTS: it stays closed, and no clock opens
            // it. Every subscription the closed connection left unanswered
            // is over, as one the node refused is. What `why` says of the
            // key is the terminals', whoever was told. And the screen says
            // "not live" with the sentence (a guest's own: a guest has no
            // sign-in).
            Sent::Hello => {
                let text = format!("{why:#}");
                let asked: Vec<u32> = self
                    .subs
                    .iter()
                    .filter(|(_, entry)| entry.command.is_some())
                    .map(|(sub, _)| *sub)
                    .collect();
                for sub in asked {
                    if let Some(entry) = self.subs.remove(&sub) {
                        if let Some(socket) = &self.socket {
                            let _ = socket.send(events::Command::Unsubscribe { sub });
                        }
                        self.sub_failed(&entry.app);
                        self.broker.host_fail(entry.call, &text);
                    }
                }
                if psibase_client_plugin::failure_parts(&text).0 == kind::KEY_REPLACED {
                    self.key_replaced();
                }
                self.connection = events::Connection::NotLive(match self.user.is_empty() {
                    true => GUESTS_ARE_NOT_TAKEN.to_string(),
                    false => text,
                });
            }
        }
    }

    /// A RENEWAL DID NOT HELP: the node gave this process a token at a
    /// sign-in, and refused for the sign-in the read sent again with it
    /// (`carried`). THE STOP IS SET for the sign-in this session is
    /// ([`Stop`]), whatever token this client holds by now: that this
    /// process's renewal did not help is true of the sign-in. (One that
    /// stands for it already stays as it is.) AND THAT IS THE VERDICT on
    /// this process's own token: "no verdict yet" is over.
    ///
    /// THE REFUSAL IS OF THE TOKEN THE SEND CARRIED. Where this process
    /// was given another since (a later renewal: the send was at the node
    /// all that time), nothing is set: the refusal is that read's answer,
    /// or that transaction's, and says nothing of the token given since.
    ///
    /// The terminals are led to the sign-in where the refused token is
    /// still the one held: nothing is left to try. Where this client holds
    /// another by now (another terminal's renewal was taken meanwhile),
    /// nobody is led yet: the node may take that one. The next read that
    /// is told under the stop leads ([`Driver::not_taken`]).
    ///
    /// All of it is kept at the holder, in one step under its lock: the
    /// stop and the verdict are every driver's there. Whose terminals are
    /// led is this driver's own ([`Driver::lead_once`]).
    fn did_not_help(&mut self, carried: Option<String>) {
        let which = self.own_sign_in();
        // (The token held when the stop is set; none where the refusal is
        // not of the token given.)
        let held = self.node.token.renewal(|held, shared| {
            if carried != shared.given {
                return None;
            }
            shared.no_verdict = false;
            if !shared.stands_for(&which) {
                shared.stops += 1;
                let number = shared.stops;
                shared.stop = Some(Stop { which, number });
            }
            Some(held.clone())
        });
        if held == Some(carried) {
            self.lead_once();
        }
    }

    /// THIS DRIVER'S terminals are led to the sign-in
    /// ([`Driver::sign_in_ended`]), ONCE for the stop that stands, by its
    /// number ([`Renewal::led`]): a terminal whose person left the sign-in
    /// screen is not told again at every read. Each driver on the holder
    /// leads its own terminals for a stop, whichever driver set it.
    /// (Nobody signed in, a guest's new token that did not help: there is
    /// no sign-in to lead anybody to.)
    fn lead_once(&mut self) {
        if self.user.is_empty() {
            return;
        }
        let holder = &self.node.token;
        let stop = holder.renewal(|_, shared| shared.stop.as_ref().map(|stop| stop.number));
        match stop {
            Some(number) if Some(number) != self.renewal.led => self.renewal.led = Some(number),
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

    /// THE FILE THIS SESSION'S SIGN-IN IS KEPT IN ([`KeptIn`]): the home's
    /// session file, or, for a session beside the home's own
    /// ([`Driver::session_beside`]), the file of the network it is on.
    fn kept_in(&self) -> KeptIn {
        KeptIn {
            home: self.home.clone(),
            beside: self.beside.clone(),
        }
    }

    /// WHICH SIGN-IN OF ITS FILE THIS SESSION IS ([`Driver::kept_in`]), if
    /// it is that file's at all: what was noted when the session began (a
    /// process somebody sits at, a broker process:
    /// [`Driver::note_session`], which is the home's own session's); for a
    /// session that notes nothing (a command's run, a session beside the
    /// home's own), what the file says now. None where that names another
    /// network, another account or another key than this session acts
    /// with, and where the file of a network beside the home's is not
    /// there: such a session's token is kept by this process alone.
    fn own_sign_in(&self) -> Option<WhichSignIn> {
        let which = match &self.session_seen {
            Some((seen, _)) => seen.clone(),
            None => self.kept_in().says()?.which_sign_in(),
        };
        self.is_sign_in_of(&which).then_some(which)
    }

    /// Whether `which` names the network, the account and the key this
    /// session acts with: only then is a token of that file this
    /// session's. THE NETWORK IS COMPARED BY THE CHAIN'S ID, the one this
    /// driver was made with. THE NODE'S ADDRESS IS NOT COMPARED: it says
    /// how a network is reached, and one network is reached at more than
    /// one address, with the same chain's id at each.
    pub(super) fn is_sign_in_of(&self, which: &WhichSignIn) -> bool {
        !self.user.is_empty()
            && which.chain.as_deref() == Some(self.chain.as_str())
            && which.user.as_deref() == Some(self.user.as_str())
            && which.key.is_some()
            && which.key == self.key
    }

    /// WHAT THE TRIAL OF THIS SESSION'S KEY NEEDS TO KEEP ITS TOKEN
    /// ([`Trial`]), as things are now: taken when the trial begins.
    ///
    /// NONE WHERE THE SESSION IS OVER: NO TRIAL IS MADE. The home's
    /// session file is looked at here first, as before a transaction
    /// reaches the key ([`Driver::look_at_session`]). Nothing is signed
    /// for a session that is over by the key of who was signed in, and a
    /// trial is a sign-in that key signs: its token, kept, would be a new
    /// sign-in for a session that may have none. The terminals are told
    /// what the home says now, at their next turn.
    pub(super) fn trial(&mut self) -> Option<Trial> {
        if self.look_at_session() {
            return None;
        }
        Some(Trial {
            file: self.kept_in(),
            which: self.own_sign_in(),
            holder: self.node.token.clone(),
            began_with: self.node.token.get(),
        })
    }

    /// AN APP'S FILE IS ASKED OF ITS SITE, AND THIS DRIVER'S THREAD WAITS
    /// FOR IT. `fetch`: one request, made with the apps' own way to the
    /// node it is handed, which holds the token held when the request is
    /// made IN A HOLDER OF ITS OWN ([`Apps::with`]): what a site refuses is
    /// that token, whatever is held by then.
    ///
    /// REFUSED FOR THE SIGN-IN ([`FileRefused::of_the_sign_in`]), it goes
    /// the road of a refused read ([`Driver::read_answered`]), by the same
    /// rules:
    ///
    /// - a file asked for once: [`Driver::file_not_taken`], and where that
    ///   comes to another token the file is asked for once more;
    /// - one asked for again with a token taken from the home's file: the
    ///   same, and this time by this process's own sign-in;
    /// - one asked for again with the token this process's own sign-in
    ///   was given: THE RENEWAL DID NOT HELP ([`Driver::did_not_help`]),
    ///   and the file is not asked for again.
    ///
    /// A file THERE on its send again is the node's word that it takes
    /// the token that send carried, as a read's answer is
    /// ([`Driver::taken`]). Any other failure is what it was, and says
    /// nothing of a token.
    ///
    /// NOBODY IS SIGNED IN: as before, the site's own status, and no road.
    /// A guest has no sign-in the network could have stopped taking; and
    /// the one thing that gets a guest another token is a task on this
    /// driver's own runtime ([`Driver::renew`]), whose one thread is the
    /// one that waits here. A FILE THAT CAME WITH THE NODE'S SIGN IS THE
    /// ASKER'S THERE: the apps were told that nobody is signed in when
    /// this driver was made ([`Apps::asked_by_nobody`]).
    pub(super) fn fetched<T>(&mut self, fetch: impl Fn(&Apps) -> Result<T>) -> Result<T> {
        self.fetched_and(fetch).0
    }

    /// [`Driver::fetched`], and what the fetch says of the trial of the
    /// session's key ([`KeyTrial`]): answered, where the node took or
    /// refused a sign-in THIS FETCH BEGAN ([`Driver::file_not_taken`]).
    fn fetched_and<T>(&mut self, fetch: impl Fn(&Apps) -> Result<T>) -> (Result<T>, KeyTrial) {
        let holder = self.node.token.clone();
        // Whether the next request is a send again.
        let mut again = false;
        let mut trial = KeyTrial::Due;
        loop {
            // The token the request goes with, and whose it is, in one look.
            let (carried, own) = holder
                .renewal(|held, shared| (held.clone(), held.is_some() && *held == shared.given));
            let how = again.then_some(match own {
                true => Again::OurOwn,
                false => Again::TheFiles,
            });
            let result = fetch(&self.apps.with(carried.clone()));
            let refused = result
                .as_ref()
                .err()
                .and_then(|error| error.downcast_ref::<FileRefused>());
            if !refused.is_some_and(FileRefused::of_the_sign_in) || self.user.is_empty() {
                if result.is_ok() {
                    self.taken(how, &carried);
                }
                return (result, trial);
            }
            let with_the_files = match how {
                None => false,
                Some(Again::TheFiles) => true,
                Some(Again::OurOwn) => {
                    self.did_not_help(carried);
                    return (ended_with(SIGN_IN_NOT_TAKEN), trial);
                }
            };
            let (went_on, answered) = self.file_not_taken(&carried, with_the_files);
            trial = trial.or(answered);
            if let Err(ended) = went_on {
                return (Err(ended), trial);
            }
            again = true;
        }
    }

    /// THE SITE DID NOT TAKE THE TOKEN an app's file was asked for with
    /// (`carried`). `with_the_files`: as [`Driver::not_taken`] has it,
    /// whose steps these are, WALKED AT ONCE ON THIS THREAD: it is the
    /// loop's own, so no answer can be read from the loop meanwhile.
    /// `Ok`: this client holds another token to ask with. `Err`: the road
    /// ended in the sign-in ([`EndedInTheSignIn`]).
    ///
    /// The home's session is looked at first (over: nothing is signed).
    /// How this driver would sign in is asked BEFORE the look at the
    /// holder ([`Driver::way`]), so that ONE look does it all
    /// ([`Shared::road`]): it finds the stop, or another token, or a
    /// sign-in that is being made, or it begins one. And that same look
    /// puts A CHANNEL OF THIS FETCH'S OWN on the holder's list: whatever
    /// makes a sign-in tells its answer there, as to every driver
    /// ([`keep_and_tell`]). So a sign-in that is being made, by any driver
    /// on the holder, is WAITED FOR HERE, and so is the one this fetch
    /// begins ([`Driver::renew`]): one sign-in at a time, across a fetch
    /// too. The first answer told after that look is that sign-in's: none
    /// was being made beside it, and none begins before it ends. THE
    /// CHANNEL LEAVES THE LIST WITH THE FETCH: nothing reads it after.
    ///
    /// One step of a read's road has no place here: "a sign-in ended, and
    /// this driver's loop has not read its answer yet" ([`Driver::unread`]).
    /// The loop reads nothing while its thread fetches; a file refused
    /// after a sign-in that gave no token begins the next.
    ///
    /// WITH IT, WHAT THIS SAYS OF THE TRIAL OF THE SESSION'S KEY
    /// ([`KeyTrial`]): answered, where THIS FETCH BEGAN the sign-in and the
    /// node took or refused it. A sign-in it only waited for is another
    /// driver's, or an earlier one of this driver's: not answered.
    fn file_not_taken(
        &mut self,
        carried: &Option<String>,
        with_the_files: bool,
    ) -> (Result<()>, KeyTrial) {
        if self.look_at_session() {
            return (ended_with(SIGN_IN_NOT_TAKEN), KeyTrial::Due);
        }
        let way = self.way(carried);
        let (which, holder) = (self.own_sign_in(), self.node.token.clone());
        let (hears, told) = tokio::sync::mpsc::unbounded_channel();
        let refused = Refused {
            driver: &hears,
            which: &which,
            carried,
            with_the_files,
            hello: false,
        };
        let ended = match holder.renewal(|held, shared| shared.road(held, &refused, way.is_ok())) {
            Road::Again => (Ok(()), KeyTrial::Due),
            // (A verdict by a close is a connection's alone.)
            Road::Stopped | Road::Verdict => {
                self.lead_once();
                (ended_with(SIGN_IN_NOT_TAKEN), KeyTrial::Due)
            }
            Road::Waits(_) => (self.file_told(told).0, KeyTrial::Due),
            Road::SignIn(number) => match way {
                Ok(by) => {
                    self.renew(by, which, number);
                    self.file_told(told)
                }
                Err(NoWay::Nothing) => (ended_with(SIGN_IN_NOT_TAKEN), KeyTrial::Due),
                Err(NoWay::Locked) => {
                    self.sign_in_ended();
                    (ended_with(SIGN_IN_NOT_TAKEN), KeyTrial::Due)
                }
            },
        };
        holder.renewal(|_, shared| shared.drivers.retain(|known| !known.same_channel(&hears)));
        ended
    }

    /// THE SIGN-IN A FETCH WAITS FOR HAS ITS ANSWER, on the fetch's own
    /// channel (`told`): a token (the holder has it: the file is asked for
    /// once more), or how the file's road ends. Waited for on a thread of
    /// its own, as the file itself is: this thread runs the driver's
    /// runtime, and may not wait in it. With it, whether that answer is
    /// THE NODE'S WORD ON THE KEY ([`KeyTrial::Answered`]): a token, or its
    /// refusal. A sign-in that could not be made is no word of the node's;
    /// why it could not is for whoever develops, as where a driver's loop
    /// reads that answer ([`Driver::renewed`]).
    fn file_told(
        &mut self,
        mut told: tokio::sync::mpsc::UnboundedReceiver<Msg>,
    ) -> (Result<()>, KeyTrial) {
        match std::thread::spawn(move || told.blocking_recv()).join() {
            Ok(Some(Msg::Renewed(_, Renewed::Token(_)))) => (Ok(()), KeyTrial::Answered),
            Ok(Some(Msg::Renewed(_, Renewed::Refused))) => {
                self.key_replaced();
                (ended_with(super::KEY_WAS_REPLACED), KeyTrial::Answered)
            }
            // Not made: nothing is kept, and the next refused request
            // tries again.
            Ok(Some(Msg::Renewed(_, Renewed::NotMade(why)))) => {
                crate::dev_log(&format!(
                    "{}: the sign-in the network no longer takes was not renewed: {why}",
                    self.user
                ));
                (ended_with(SIGN_IN_NOT_TAKEN), KeyTrial::Due)
            }
            _ => (ended_with(SIGN_IN_NOT_TAKEN), KeyTrial::Due),
        }
    }

    /// An app's client plugin, fetched as [`Driver::fetched`] fetches.
    pub fn plugin(&mut self, service: &str) -> Result<Code> {
        self.fetched(|apps| apps.plugin(service))
    }

    /// An app's terminal view, fetched as [`Driver::fetched`] fetches.
    pub fn view(&mut self, service: &str) -> Result<Code> {
        self.fetched(|apps| apps.view(service))
    }

    /// WHETHER `app`'S SITE GIVES `file` (its site serves one, or `--dev`
    /// has one), asked as [`Driver::fetched`] asks. A file that is not
    /// there, for whatever reason of the site's own: no. `Err` ONLY WHERE
    /// THE ROAD ENDED IN THE SIGN-IN ([`EndedInTheSignIn`]): that is no
    /// word on the file, and whoever asks for files in a row ends there.
    pub fn has(&mut self, app: &str, file: &str) -> Result<bool> {
        self.has_and(app, file).0
    }

    /// [`Driver::has`], and what the fetch says of the trial of the
    /// session's key ([`Driver::fetched_and`]).
    fn has_and(&mut self, app: &str, file: &str) -> (Result<bool>, KeyTrial) {
        let (fetched, trial) = self.fetched_and(|apps| apps.bytes(app, file));
        let has = match fetched {
            Ok(_) => Ok(true),
            Err(ended) if ended.is::<EndedInTheSignIn>() => Err(ended),
            Err(_) => Ok(false),
        };
        (has, trial)
    }

    /// THE APPS OF `candidates` THAT HAVE A TERMINAL VIEW, for a home
    /// screen's list: each one's site is asked for the file, in a row.
    /// THE ROW ENDS AT THE FIRST FILE THAT ENDS IN THE SIGN-IN: no further
    /// file is asked for, so no sign-in is tried for each app of a list.
    /// What was found before it stays in the list. With the list, the
    /// sentence it ended with, to be shown once; none: every candidate
    /// was asked. AND WHAT THE LIST HANDS THE OPEN IT WAS MADE FOR, of the
    /// trial of the session's key ([`KeyTrial`]).
    pub fn with_a_view(
        &mut self,
        candidates: Vec<String>,
    ) -> (Vec<String>, Option<String>, KeyTrial) {
        let (mut listed, mut trial) = (Vec::new(), KeyTrial::Due);
        for app in candidates {
            let (has, answered) = self.has_and(&app, VIEW_FILE);
            trial = trial.or(answered);
            match has {
                Ok(true) => listed.push(app),
                Ok(false) => {}
                Err(ended) => return (listed, Some(format!("{ended:#}")), trial),
            }
        }
        (listed, None, trial)
    }
}

/// THE SIGN-IN ITSELF, as `psicl login` makes it and as the trial of a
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

/// THE FILE A SESSION'S SIGN-IN IS KEPT IN: the home's session file, or,
/// for a session beside the home's own, the file of the network that
/// session is on ([`crate::networks`]). WHICH OF THE TWO IS SAID WHEN THE
/// DRIVER IS MADE ([`Driver::session_beside`]), and nothing here chooses
/// by what a file says: a session beside the home's own neither reads nor
/// writes the home's file, and the home's own session no file beside it.
#[derive(Clone)]
pub(super) struct KeptIn {
    home: Home,
    /// The address of the network beside the home's own. None: the file
    /// is the home's own.
    beside: Option<String>,
}

impl KeptIn {
    /// What the file says now. None: the file of a network beside the
    /// home's own is not there, or is nobody's
    /// ([`crate::networks::side`]). (The home's own file that is not there
    /// says a session of nobody's: [`Session::load`].)
    fn says(&self) -> Option<Session> {
        match &self.beside {
            None => Some(Session::load(&self.home)),
            Some(address) => crate::networks::side(&self.home, address),
        }
    }

    /// The file is written: the home's own as every writer writes it
    /// ([`Session::save`]), a network's beside it as that one is written
    /// ([`crate::networks::save_side`]).
    fn write(&self, session: &Session) -> Result<()> {
        match &self.beside {
            None => session.save(&self.home),
            Some(address) => crate::networks::save_side(&self.home, address, session),
        }
    }
}

/// THE NEW TOKEN IS KEPT IN THE FILE THE SESSION'S SIGN-IN IS KEPT IN
/// (`file`: [`KeptIn`]), where that file still says the session it was
/// made for (`which`: the same network, account, key and number of the
/// sign-in). The token is written and nothing else of the file changes:
/// THE NUMBER STAYS, for a renewal is no person's sign-in. The home's
/// other terminals take a token written to the home's file at their next
/// look ([`Driver::look_at_session`]), and none of them ends for it.
///
/// Where the file says another session by now (somebody signed out, or in
/// again, meanwhile), where the file of a network beside the home's own is
/// not there, or this session is none of its file's (`which` is none),
/// NOTHING IS WRITTEN, to that file or to any other: the token is this
/// process's alone.
///
/// TWO TERMINALS THAT RENEW AT THE SAME MOMENT each write their token: the
/// later write stands, and the other takes it at its next look.
///
/// THE LIMIT, accepted: the file is read and then written. A person's
/// sign-in that another process writes in the instant between is written
/// over by this. The token written is this session's own, of an account
/// this home's person held: nothing is gained by anyone. The person who
/// signed in finds at the next look that the home says another session.
fn kept(file: &KeptIn, which: Option<&WhichSignIn>, token: &str) {
    let Some(mut session) = file.says() else {
        crate::dev_log(
            "the renewed token is not written: the session's file is not there, or is nobody's",
        );
        return;
    };
    if which != Some(&session.which_sign_in()) {
        crate::dev_log("the renewed token is not written: the session's file says another session");
        return;
    }
    session.token = Some(token.to_string());
    if let Err(error) = file.write(&session) {
        crate::dev_log(&format!(
            "the renewed token could not be written to the session's file: {error:#}"
        ));
    }
}

/// THE TRIAL OF A SESSION'S KEY ([`Driver::check_key`]) KEEPS THE TOKEN ITS
/// SIGN-IN IS GIVEN. What it needs for that, as things were when the trial
/// began ([`Driver::trial`]), handed to the trial's thread.
pub(super) struct Trial {
    /// The file this session's sign-in is kept in, and the sign-in this
    /// session is: for that file ([`kept`]).
    file: KeptIn,
    which: Option<WhichSignIn>,
    /// The token's holder, and the token it had when the trial began.
    holder: Held,
    began_with: Option<String>,
}

impl Trial {
    /// THE NODE GAVE THE TRIAL'S SIGN-IN A TOKEN: it is the session's from
    /// now on, as a renewal's is. The holder has it, it is the token this
    /// process was given ([`Shared`]), and the file the session's sign-in
    /// is kept in has it where that still says this session, under the
    /// number it had ([`kept`]). The token it takes the place of is not
    /// ended by this.
    ///
    /// ONLY WHERE THE HOLDER STILL HAS THE TOKEN THE TRIAL BEGAN WITH, in
    /// one look and write under its lock. A renewal's token that came
    /// meanwhile, or another terminal's that a look took, stands: the
    /// trial's is dropped, and nothing is written.
    ///
    /// THERE IS NO "NO VERDICT YET" ON A TRIAL'S TOKEN, and one that stood
    /// for the token before it ends here. Nothing waits for a trial, so
    /// nothing is sent again with its token and no verdict on it would
    /// ever be heard: its end would be "once more, refused, the stop",
    /// where one renewal is right. A read refused with it is renewed for,
    /// once; sent again with it and refused, that is a renewal that did
    /// not help ([`Driver::did_not_help`]). A stop that stands is not
    /// touched: it is for the sign-in.
    ///
    /// Nobody is told, for nothing waits. (An event socket that rests
    /// connects when its driver's look finds the file's token changed:
    /// [`Driver::look_at_session`].)
    pub(super) fn keep(&self, token: &str) {
        let stood = self.holder.renewal(|held, shared| {
            if *held != self.began_with {
                return false;
            }
            *held = Some(token.to_string());
            shared.given = Some(token.to_string());
            shared.no_verdict = false;
            true
        });
        if stood {
            kept(&self.file, self.which.as_ref(), token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checker::tests::{is_record_asked, record_answer};
    use crate::checkers::tests::{checkers_answer, the_standard_checkers, CHECKERS_LINE};
    use crate::driver::status;
    use crate::driver::tests::{
        a_driver, a_driver_at, alice_can_sign, asks_host, error_stream, has_a_locked_key,
        the_users_record, the_view_asks, OwnHome,
    };
    use crate::node::tests::{
        a_root, a_signing_head, applied_with, body_of, head_answer, node_at_a_unix_socket,
        node_holding_back, FarEnd, HeldBack, HEAD_LINE, HELD_BACK,
    };
    use crate::views::tests::Fake;
    use psibase_client_plugin::envelope::{CANCEL, ERROR};
    use psibase_client_plugin::host;
    use psibase_client_plugin::stamp::Stamped;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
    use tokio_tungstenite::tungstenite::Message;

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
        /// Nothing, until the test says ([`the_read_held_back`] has the
        /// sign-in as the node holds it; [`a_sign_ins_answer`]).
        Held,
    }

    /// What every token begins with that the node of a test gives at a
    /// sign-in ([`SignIn::Gives`]).
    const GIVEN: &str = "alices-renewed-";

    /// A guest's sign-in, as the node gets it; the token a guest's session
    /// of these tests begins with; and what every token begins with that
    /// the node gives a guest ([`SignIn::Gives`]).
    const GUEST_LINE: &str = "POST /guest-login HTTP/1.1";
    const A_GUESTS: &str = "a-guests-session";
    const GUEST_GIVEN: &str = "a-guests-renewed-";

    /// What the node answers a sign-in it gives a token for: one that
    /// begins with `begins`, the `n`-th.
    fn a_sign_ins_answer(begins: &str, n: usize) -> (&'static str, String, Vec<u8>) {
        (
            "200 OK",
            "Content-Type: application/json\r\n".to_string(),
            format!(r#"{{"access_token":"{begins}{n}","token_type":"bearer"}}"#).into_bytes(),
        )
    }

    /// The node's failure of its own at a sign-in: it says nothing of the key.
    fn the_node_is_stopping() -> (&'static str, String, Vec<u8>) {
        (
            "503 Service Unavailable",
            String::new(),
            b"the node is stopping".to_vec(),
        )
    }

    /// WHICH TOKENS THE NODE OF A TEST TAKES for a read: those that begin
    /// with one of the names the test gave. The test may give other names
    /// later: a token's time ends, another terminal's is taken. And what
    /// happens elsewhere at each read the node gets, where the test says
    /// so ([`Takes::at_each_read`]). And what the node does with its NEXT
    /// reads whatever they carry, where the test says so
    /// ([`Takes::the_next_reads_go`]); with its next pushes
    /// ([`Takes::the_next_pushes_go`]); with the next requests for an
    /// app's plugin file ([`Takes::the_next_plugin_files_go`]); and with
    /// the next requests for a service's door
    /// ([`Takes::the_next_doors_go`]).
    #[derive(Clone)]
    struct Takes(
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        Elsewhere,
        Said,
        SaidOfPushes,
        Said,
        Said,
    );

    /// What a test said of its node's next pushes, in the order the node
    /// gets them.
    type SaidOfPushes = std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<Push>>>;

    /// What the node of a test does with a pushed transaction.
    #[derive(Clone, Copy)]
    enum Push {
        /// 401, [`NO_SESSION`]: as one pushed for a block above its head
        /// whose token it does not take.
        NoSession,
        /// Applied, in block 70: as one whose token it takes.
        Applied,
        /// 409, [`TOO_LATE`]: its head did not get to the block in its time.
        TooLate,
        /// 401, in words that do not say "not tried".
        Unauthorized,
        /// Nothing, until the test says ([`the_push_held_back`],
        /// [`the_node_says`]).
        Held,
    }

    /// How every push begins, as the node gets it; and the push of a
    /// transaction for block 70, whole.
    const PUSH_BEGINS: &str = "POST /push_transaction?";
    const PUSH_LINE: &str = "POST /push_transaction?wait_for=block&after=70 HTTP/1.1";
    /// The node's words where it does not try a transaction for want of a
    /// session (status 401), and where its head did not get to the block
    /// in its time (409).
    const NO_SESSION: &str = "Not tried: the transaction asked to be tried at or after block 70, which is above this node's head, block 68. A node holds a transaction for a later block only for a request that carries an account's session.";
    const TOO_LATE: &str = "Not tried: the transaction asked to be tried at or after block 70, and this node's head is at block 68 after 3 s";
    /// What a plugin is told where its TRANSACTION ended in the sign-in:
    /// the read's kind and sentence ([`NOT_TAKEN`], [`REPLACED`]), and
    /// that nothing was applied.
    const PUSH_NOT_TAKEN: &str = "not-signed-in: the network no longer takes this sign-in; the transaction was not tried, so nothing was applied";
    const PUSH_REPLACED: &str = "key-replaced: this account's key was replaced; sign in again; the transaction was not tried, so nothing was applied";

    /// What the node of a test answers a push, as `how` says.
    fn a_pushs_answer(how: Push) -> (&'static str, String, Vec<u8>) {
        match how {
            Push::NoSession => (
                "401 Unauthorized",
                String::new(),
                NO_SESSION.as_bytes().to_vec(),
            ),
            Push::Applied => (
                "200 OK",
                "Content-Type: application/octet-stream\r\n".to_string(),
                psio::to_pssz(&applied_with(a_root(&[b"paid"]))),
            ),
            Push::TooLate => ("409 Conflict", String::new(), TOO_LATE.as_bytes().to_vec()),
            Push::Unauthorized => (
                "401 Unauthorized",
                String::new(),
                b"sign-in required".to_vec(),
            ),
            Push::Held => (HELD_BACK, String::new(), Vec::new()),
        }
    }

    /// What a test has happen elsewhere at each read its node gets.
    type Elsewhere = std::sync::Arc<std::sync::Mutex<Option<Box<dyn FnMut() + Send>>>>;

    /// What a test said of its node's next reads, in the order the node
    /// gets them.
    type Said = std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<Then>>>;

    /// What the node of a test does with a read, whatever token it
    /// carries, where the test said so ([`Takes::the_next_reads_go`]).
    #[derive(Clone, Copy)]
    enum Then {
        /// 401, "sign-in required", WITH THE NODE'S SIGN ([`THE_SIGN`]): as
        /// a read whose token it does not take.
        Refused,
        /// [`ANSWER`]: as a read whose token it takes.
        Answered,
        /// 503: a failure of the node's own, which says nothing of the token.
        Fails,
        /// Nothing, until the test says ([`the_read_held_back`], [`let_go`]).
        Held,
        /// This status and this body, with the node's sign (true) or
        /// without it: a service's own word, or what a node says on
        /// another status of a token it passed over.
        Says(&'static str, bool, &'static [u8]),
        /// This status, with the node's sign (true) or without it, AND A
        /// BODY THAT CANNOT BE READ: the answer says that its body is
        /// packed (gzip), and its bytes are no gzip stream. The answer's
        /// head came whole.
        Unreadable(&'static str, bool),
        /// Answered 307, to a host outside the network
        /// ([`ELSEWHERE_LINE`]), which answers whatever reaches it 401 and
        /// writes the sign's words itself.
        Elsewhere,
    }

    /// THE NODE'S SIGN THAT THE TOKEN A REQUEST CAME WITH WAS PASSED OVER,
    /// as a header line of its answer (packages/local/XHttp,
    /// `signPassedOver`; gofractally/psibase#3440).
    const THE_SIGN: &str = "WWW-Authenticate: Bearer error=\"invalid_token\"\r\n";

    /// The sign for the answer to `request`, as a node writes it: where
    /// the request named a token. (To a request that came with none a node
    /// says nothing of a token.)
    fn the_sign_for(request: &[u8]) -> String {
        match the_token_sent(request) {
            Some(_) => THE_SIGN.to_string(),
            None => String::new(),
        }
    }

    /// What the node of a test answers a read (`request`): as one whose
    /// token it takes (`taken`), or 401 with its sign.
    fn a_reads_answer(taken: bool, request: &[u8]) -> (&'static str, String, Vec<u8>) {
        match taken {
            true => ("200 OK", String::new(), ANSWER.to_vec()),
            false => (
                "401 Unauthorized",
                the_sign_for(request),
                b"sign-in required".to_vec(),
            ),
        }
    }

    /// What the node of a test answers where the test said the status and
    /// the body ([`Then::Says`]): with its sign, or without.
    fn says(status: &'static str, sign: bool, body: &[u8]) -> (&'static str, String, Vec<u8>) {
        let head = match sign {
            true => THE_SIGN.to_string(),
            false => String::new(),
        };
        (status, head, body.to_vec())
    }

    /// What the node of a test answers where the test said the status and
    /// a body that cannot be read ([`Then::Unreadable`]): with its sign or
    /// without it, said to be gzip, and bytes that are no gzip stream.
    fn says_what_does_not_unpack(
        status: &'static str,
        sign: bool,
    ) -> (&'static str, String, Vec<u8>) {
        let (status, head, body) = says(status, sign, b"no gzip stream");
        (status, format!("{head}Content-Encoding: gzip\r\n"), body)
    }

    /// How a read followed to the host outside the network its 307 names
    /// ([`Then::Elsewhere`]) reaches that host, as the host gets it; and
    /// what the host answers it: 401, with the sign's words written by
    /// itself.
    const ELSEWHERE_LINE: &str = "POST /elsewhere HTTP/1.1";
    const SIGN_IN_AGAIN: &[u8] = b"sign in again";

    /// A read is answered 307, to a host outside the network at the port
    /// `request` came to (the test's one listener plays that host too:
    /// every name under `localhost` is this machine).
    fn sent_elsewhere(request: &[u8]) -> (&'static str, String, Vec<u8>) {
        let request = String::from_utf8_lossy(request).to_ascii_lowercase();
        let port = request
            .lines()
            .find_map(|line| line.strip_prefix("host: "))
            .and_then(|host| host.rsplit_once(':'))
            .map_or("0", |(_, port)| port)
            .trim()
            .to_string();
        (
            "307 Temporary Redirect",
            format!("Location: http://outside.localhost:{port}/elsewhere\r\n"),
            Vec::new(),
        )
    }

    impl Takes {
        fn of(tokens: &[&str]) -> Takes {
            let takes = Takes(
                Default::default(),
                Default::default(),
                Default::default(),
                Default::default(),
                Default::default(),
                Default::default(),
            );
            takes.now(tokens);
            takes
        }

        /// THE NEXT REQUESTS FOR A SERVICE'S DOOR the node gets
        /// ([`DOOR_LINE`]), in the order it gets them, go as `said`: this
        /// status and these words ([`Then::Says`]), or held back
        /// ([`Then::Held`]). Those after them: 404, the service publishes
        /// no schema.
        fn the_next_doors_go(&self, said: &[Then]) {
            *self.5.lock().unwrap() = said.iter().copied().collect();
        }

        /// What the test said of the door the node was asked for just now,
        /// if it said.
        fn said_of_this_door(&self) -> Option<Then> {
            self.5.lock().unwrap().pop_front()
        }

        /// THE NEXT REQUESTS FOR AN APP'S PLUGIN FILE the node gets, in the
        /// order it gets them, go as `said`: 401 ([`Then::Refused`]) or
        /// 503 ([`Then::Fails`]). Those after them: 404, the node has none.
        fn the_next_plugin_files_go(&self, said: &[Then]) {
            *self.4.lock().unwrap() = said.iter().copied().collect();
        }

        /// What the test said of the plugin file the node was asked for
        /// just now, if it said.
        fn said_of_this_plugin_file(&self) -> Option<Then> {
            self.4.lock().unwrap().pop_front()
        }

        /// THE NEXT PUSHES THE NODE GETS, in the order it gets them, go as
        /// `said`, whatever token each carries; the pushes after them by
        /// the token: applied where the node takes it, and not tried for
        /// want of a session where it does not.
        fn the_next_pushes_go(&self, said: &[Push]) {
            *self.3.lock().unwrap() = said.iter().copied().collect();
        }

        /// What the node does with the push it got just now.
        fn this_push_goes(&self, request: &[u8]) -> Push {
            let said = self.3.lock().unwrap().pop_front();
            said.unwrap_or(match self.the_token_of(request) {
                true => Push::Applied,
                false => Push::NoSession,
            })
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

        /// Whether the node takes `token` now, as a message of the event
        /// socket names one. (A message that names none is played as one
        /// whose token is not taken: no query of these tests is to name
        /// none.)
        fn takes(&self, token: &Option<String>) -> bool {
            let taken = self.0.lock().unwrap();
            token
                .as_ref()
                .is_some_and(|token| taken.iter().any(|begins| token.starts_with(begins)))
        }
    }

    /// A NODE THAT NO LONGER TAKES THE TOKEN ALICE'S SESSION BEGAN WITH.
    /// A read of shop it answers 401, "sign-in required", WITH ITS SIGN
    /// THAT THE TOKEN WAS PASSED OVER ([`THE_SIGN`]; none where the read
    /// named no token), unless the read
    /// carries a token the node takes (`takes`: the test says which, and
    /// may say otherwise later): then [`ANSWER`]. A pushed transaction it
    /// applies where the push carries a token it takes, and does not try,
    /// for want of a session, where not ([`Push`]; the test may say
    /// otherwise for its next pushes). A sign-in it answers as
    /// `sign_in` says. A signer is given the head, alice's record
    /// (`record`) and the network's key checkers. AN APP'S VIEW FILE goes
    /// as a read of shop does ([`VIEW_LINE`]): a module where the request
    /// carries a token the node takes, 401 where not, or as the test said
    /// of its next reads. AN APP'S PLUGIN FILE ([`FILE_LINE`]): 404, the
    /// node has none, unless the test said 401 or 503 of the next ones
    /// ([`Takes::the_next_plugin_files_go`]). A SERVICE'S DOOR
    /// ([`DOOR_LINE`]): 404, the service publishes no schema, unless the
    /// test said otherwise of the next ones
    /// ([`Takes::the_next_doors_go`]). Anything else: 404. It has an
    /// event socket: the test has the node's end of each one opened
    /// ([`Played`]). And it holds a read's answer back where the test said
    /// so ([`Then::Held`]): the test has each such read as the node holds
    /// it.
    async fn a_node_that_no_longer_takes_the_token(
        record: Vec<u8>,
        sign_in: SignIn,
        takes: Takes,
    ) -> (Node, Played) {
        such_a_node(None, record, sign_in, takes).await
    }

    /// [`a_node_that_no_longer_takes_the_token`], LISTENING WHERE `at`
    /// SAYS: on a unix socket at that path, binding no port
    /// ([`node_at_a_unix_socket`]); none: on a port of its own.
    async fn such_a_node(
        at: Option<&std::path::Path>,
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
                        a_sign_ins_answer(GIVEN, given.fetch_add(1, Ordering::SeqCst) + 1)
                    }
                    SignIn::Refuses => (
                        "500 Internal Server Error",
                        String::new(),
                        b"Login failed".to_vec(),
                    ),
                    SignIn::Fails => the_node_is_stopping(),
                    SignIn::Held => (HELD_BACK, String::new(), Vec::new()),
                }
            } else if line == GUEST_LINE {
                // (A guest's sign-in: a token, the n-th, or the node's own
                // failure.)
                match sign_in {
                    SignIn::Fails => the_node_is_stopping(),
                    _ => a_sign_ins_answer(GUEST_GIVEN, given.fetch_add(1, Ordering::SeqCst) + 1),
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
                    Some(Then::Answered) => a_reads_answer(true, request),
                    Some(Then::Refused) => a_reads_answer(false, request),
                    Some(Then::Says(status, sign, body)) => says(status, sign, body),
                    Some(Then::Unreadable(status, sign)) => says_what_does_not_unpack(status, sign),
                    Some(Then::Elsewhere) => sent_elsewhere(request),
                    None => a_reads_answer(takes.the_token_of(request), request),
                }
            } else if line == ELSEWHERE_LINE {
                says("401 Unauthorized", true, SIGN_IN_AGAIN)
            } else if line == VIEW_LINE {
                // (An app's view file goes as a read does: as the test
                // said of its next reads, or by the token.)
                takes.a_read_came();
                match takes.said_of_this_read() {
                    Some(Then::Held) => (HELD_BACK, String::new(), Vec::new()),
                    Some(Then::Fails) => the_node_is_stopping(),
                    Some(Then::Answered) => a_view_files_answer(true, request),
                    Some(Then::Refused) => a_view_files_answer(false, request),
                    Some(Then::Says(status, sign, body)) => says(status, sign, body),
                    Some(Then::Unreadable(status, sign)) => says_what_does_not_unpack(status, sign),
                    Some(Then::Elsewhere) => sent_elsewhere(request),
                    None => a_view_files_answer(takes.the_token_of(request), request),
                }
            } else if line == FILE_LINE {
                // (An app's plugin file: as the test said of the next
                // ones; the node has none.)
                match takes.said_of_this_plugin_file() {
                    Some(Then::Refused) => a_reads_answer(false, request),
                    Some(Then::Fails) => the_node_is_stopping(),
                    Some(Then::Says(status, sign, body)) => says(status, sign, body),
                    _ => ("404 Not Found", String::new(), Vec::new()),
                }
            } else if line == DOOR_LINE {
                // (How a service takes a query: as the test said of the
                // next doors; it publishes no schema.)
                match takes.said_of_this_door() {
                    Some(Then::Says(status, sign, body)) => says(status, sign, body),
                    Some(Then::Held) => (HELD_BACK, String::new(), Vec::new()),
                    _ => ("404 Not Found", String::new(), Vec::new()),
                }
            } else if line.starts_with(PUSH_BEGINS) {
                a_pushs_answer(takes.this_push_goes(request))
            } else {
                ("404 Not Found", String::new(), Vec::new())
            }
        };
        let (node, lines, requests) = match at {
            Some(path) => node_at_a_unix_socket(path, play, Some(sockets), Some(holds)),
            None => node_holding_back(play, Some(sockets), Some(holds)).await,
        };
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
            let answer = a_reads_answer(taken, &held.request);
            held.answered(answer).await
        }
    }

    /// The same for a pushed transaction the node holds back
    /// ([`Push::Held`]).
    async fn the_push_held_back(
        driver: &mut Driver,
        played: &mut Played,
    ) -> Option<(HeldBack, Option<String>)> {
        the_read_held_back(driver, played).await
    }

    /// THE NODE ANSWERS A PUSH IT HELD BACK, as `how` says. (Where the
    /// node came to hold none, nothing.)
    async fn the_node_says(held: Option<(HeldBack, Option<String>)>, how: Push) {
        if let Some((held, _)) = held {
            held.answered(a_pushs_answer(how)).await
        }
    }

    /// How often a test's node got a push.
    fn pushes(lines: &Lines) -> usize {
        let lines = lines.lock().unwrap();
        lines
            .iter()
            .filter(|got| got.starts_with(PUSH_BEGINS))
            .count()
    }

    /// WHAT THE PUSHES CARRIED, in the order the node got them: the token
    /// of each; and whether each pushed THE SAME BYTES as the first, and
    /// some.
    fn the_pushes_went_with(played: &Played) -> (Vec<Option<String>>, bool) {
        let requests = played.requests.lock().unwrap();
        let pushed: Vec<(Option<String>, Vec<u8>)> = requests
            .iter()
            .filter(|request| the_line_of(request).starts_with(PUSH_BEGINS))
            .map(|request| (the_token_sent(request), body_of(request)))
            .collect();
        let the_same = pushed
            .iter()
            .all(|(_, bytes)| !bytes.is_empty() && *bytes == pushed[0].1);
        (
            pushed.into_iter().map(|(token, _)| token).collect(),
            the_same,
        )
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

    /// How an app's view file is asked of its site. The node of these tests
    /// has one, and it goes as a read does: by the token.
    const VIEW_LINE: &str = "GET /cli/cli.wasm HTTP/1.1";
    /// What the node of a test gives as an app's view file: a module, the
    /// smallest there is.
    const A_MODULE: &[u8] = b"\0asm\x01\0\0\0";

    /// What the node of a test answers a request for an app's view file
    /// (`request`): the file, as for one whose token it takes (`taken`),
    /// or 401 with its sign.
    fn a_view_files_answer(taken: bool, request: &[u8]) -> (&'static str, String, Vec<u8>) {
        match taken {
            true => (
                "200 OK",
                "Content-Type: application/wasm\r\n".to_string(),
                A_MODULE.to_vec(),
            ),
            false => a_reads_answer(false, request),
        }
    }

    /// The tokens the requests for an app's view file carried, in the
    /// order the node got them.
    fn the_views_tokens(played: &Played) -> Vec<Option<String>> {
        let requests = played.requests.lock().unwrap();
        requests
            .iter()
            .filter(|request| the_line_of(request) == VIEW_LINE)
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
    /// client, token and all. (The screen's trial keeps nothing; the
    /// trial of the session's key keeps its token, the second the node
    /// gave, and the test waits for that: the home's file is written by
    /// the trial's thread, and the test's home is not to go before it.)
    #[tokio::test]
    async fn the_sign_in_screen_and_the_trial_of_the_key_ask_the_node_as_nobody() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _plugin, home, played) =
            a_session_at_its_node("trials-as-nobody", false, SignIn::Gives, &takes, true).await;
        let screen = driver.try_sign_in("alice", "alice").await;
        driver.check_key(KeyTrial::Due);
        let kept = the_home_comes_to_say(&mut driver, &home, SECOND_GIVEN).await;
        let (records, with_a_token) = what_sign_ins_asked(&played);
        assert_eq!(
            (
                screen.map_err(|error| format!("{error:#}")),
                kept,
                count(&played.lines, LOGIN_LINE),
                records,
                with_a_token
            ),
            (Ok(()), true, 2, 2, vec![])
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

    /// A VERDICT, EITHER WAY, IS OF THE TOKEN THE SEND CARRIED. This
    /// process renews twice. The node takes the first token given for a
    /// while (a read sent once more with it is answered), then no longer,
    /// and the next refused read is renewed for by a second sign-in. THE
    /// FIRST RENEWAL'S OWN SEND AGAIN is held back by the node through all
    /// of that and LET GO LAST: it carried the first token given, and this
    /// client holds the second by then. What the node makes of it says
    /// nothing of the second token:
    ///
    /// - REFUSED, while the second token has no verdict yet (its own send
    ///   again failed for a reason of the node's): NO STOP. The plugin of
    ///   that read is told; the next read refused with the second token is
    ///   sent once more with it, as before any verdict, and answered.
    /// - ANSWERED, in the same state: "NO VERDICT YET" IS NOT OVER. The
    ///   next read refused with the second token is sent once more with
    ///   it, and not signed in for.
    /// - ANSWERED, after the second renewal did not help (its own send
    ///   again was refused: the stop, the terminal led): THE STOP STANDS.
    ///   The next refused read is told at once, and nobody is led again.
    ///
    /// Two sign-ins in all, in each. THE FAULT: a late word on an earlier
    /// token taken as one on the token given since: a stop set by it, with
    /// a sign-in screen for a sign-in nothing is known against; "no
    /// verdict yet" ended by it, and a third sign-in; a stop lifted by it,
    /// and a third sign-in.
    #[tokio::test]
    async fn a_verdict_either_way_is_of_the_token_the_send_carried_not_of_one_given_since() {
        use Then::{Answered, Fails, Held, Refused};
        let mut found = Vec::new();
        // (What the node makes of the second renewal's own send again, and
        // of the reads after it; whether it takes the first renewal's, let
        // go last; and how many reads the node may get in all.)
        let cases: [(&str, &[Then], bool, usize); 3] = [
            ("earlier-refused", &[Fails, Refused, Answered], false, 8),
            ("earlier-answered", &[Fails, Refused, Answered], true, 8),
            ("earlier-answered-stopped", &[Refused, Refused], true, 7),
        ];
        for (name, then, first_taken, most) in cases {
            let takes = Takes::of(&[]);
            let mut said = vec![Refused, Held, Refused, Answered, Refused];
            said.extend_from_slice(then);
            takes.the_next_reads_go(&said);
            let (mut driver, plugin, _home, mut played) =
                a_session_at_its_node(name, false, SignIn::Gives, &takes, true).await;
            let lines = played.lines.clone();
            // The first renewal; the node holds its own send again back.
            reads(&mut driver, &plugin, 1, "query");
            let held = the_read_held_back(&mut driver, &mut played).await;
            let carried = carried_by(&held).map(str::to_string);
            // The node takes the first token given: the verdict on it.
            reads(&mut driver, &plugin, 2, "query");
            let second = answered_within(&mut driver, &plugin, 2, &lines, (1, 4)).await;
            // Its time is over: the second renewal, and its own send again.
            reads(&mut driver, &plugin, 3, "query");
            let third = (
                answered_within(&mut driver, &plugin, 3, &lines, (2, 6)).await,
                driver.node.token.get(),
                // (As a terminal's screen takes what it is told: once.)
                std::mem::take(&mut driver.terminal(0).sign_in_not_taken),
            );
            // THE FIRST RENEWAL'S SEND AGAIN IS LET GO, LAST.
            let_go(held, first_taken).await;
            let first = answered_within(&mut driver, &plugin, 1, &lines, (2, 6)).await;
            // The next read, refused with the second token.
            reads(&mut driver, &plugin, 4, "query");
            let fourth = (
                answered_within(&mut driver, &plugin, 4, &lines, (2, most)).await,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
                driver.term(0).sign_in_not_taken,
            );
            found.push((carried, second, third, first, fourth));
        }
        let told = Err(NOT_TAKEN.to_string());
        let answer = Ok(psio::to_pssz(&ANSWER.to_vec()));
        let failed =
            Err("refused: the node refused the query (503): the node is stopping".to_string());
        let (carried, given) = (
            Some(FIRST_GIVEN.to_string()),
            Some(SECOND_GIVEN.to_string()),
        );
        let no_verdict = (failed, given.clone(), false);
        let sent_once_more = (answer.clone(), 2, 8, false);
        assert_eq!(
            found,
            [
                (
                    carried.clone(),
                    answer.clone(),
                    no_verdict.clone(),
                    told.clone(),
                    sent_once_more.clone()
                ),
                (
                    carried.clone(),
                    answer.clone(),
                    no_verdict,
                    answer.clone(),
                    sent_once_more
                ),
                (
                    carried,
                    answer.clone(),
                    (told.clone(), given, true),
                    answer,
                    (told, 2, 7, false)
                ),
            ]
        );
    }

    /// AN ANSWER TO A SEND WITH A TOKEN OF THE HOME'S FILE IS NO VERDICT ON
    /// THE TOKEN GIVEN. Another terminal of the home renewed the sign-in:
    /// the first refused read goes out again with its token, and the node
    /// holds that send back. A second read is refused with that token
    /// too, so this process signs in itself, once; its own send again
    /// fails for a reason of the node's: no verdict on the token given.
    /// THEN the node answers the send it held, which carried the other
    /// terminal's token. THAT SAYS NOTHING OF THE GIVEN ONE: the next read
    /// refused with the given token is sent once more with it, as before
    /// any verdict, and answered. One sign-in in all. THE FAULT: "no
    /// verdict yet" ended by any answered send again, so that the read
    /// refused next is signed in for a second time.
    #[tokio::test]
    async fn an_answered_send_with_the_files_token_is_no_verdict_on_the_token_given() {
        use Then::{Answered, Fails, Held, Refused};
        let takes = Takes::of(&[]);
        takes.the_next_reads_go(&[Refused, Held, Refused, Fails, Refused, Answered]);
        let (mut driver, plugin, home, mut played) =
            a_session_at_its_node("the-files-answered", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        // Another terminal of the home renewed the sign-in (the number it had).
        the_home_says(&home, "another-terminals", 4);
        reads(&mut driver, &plugin, 1, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        let carried = carried_by(&held).map(str::to_string);
        // This process's own sign-in, and its own send again.
        reads(&mut driver, &plugin, 2, "query");
        let second = (
            answered_within(&mut driver, &plugin, 2, &lines, (1, 4)).await,
            driver.node.token.get(),
        );
        // THE SEND WITH THE OTHER TERMINAL'S TOKEN IS ANSWERED, LAST.
        let_go(held, true).await;
        let first = answered_within(&mut driver, &plugin, 1, &lines, (1, 4)).await;
        // The next read, refused with the token given.
        reads(&mut driver, &plugin, 3, "query");
        let third = (
            answered_within(&mut driver, &plugin, 3, &lines, (1, 6)).await,
            count(&lines, LOGIN_LINE),
            the_tokens_reads_went_with(&played),
        );
        let answer = Ok(psio::to_pssz(&ANSWER.to_vec()));
        let failed =
            Err("refused: the node refused the query (503): the node is stopping".to_string());
        assert_eq!(
            (carried.as_deref(), second, first, third, led_to(&driver)),
            (
                Some("another-terminals"),
                (failed, Some(FIRST_GIVEN.to_string())),
                answer.clone(),
                (
                    answer,
                    1,
                    went_with(&[
                        OLD,
                        "another-terminals",
                        "another-terminals",
                        FIRST_GIVEN,
                        FIRST_GIVEN,
                        FIRST_GIVEN
                    ])
                ),
                (false, false, false)
            )
        );
    }

    // -----------------------------------------------------------------
    // A transaction the node did not try for want of a session

    /// SHOP'S VIEW IS OPEN at the session's terminal, and this client's
    /// state is of block 70 (the node told it of that block): what it
    /// sends with an account's token is pushed for that block.
    fn shops_view_is_open(driver: &mut Driver) -> Fake {
        // (No fuel app: the broker asks no plugin for a refill before it
        // hands a transaction out.)
        driver.broker.set_fuel_app("");
        let view = Fake::default();
        driver.open_view(0, "shop", Box::new(view.clone()));
        driver.settle();
        driver.told_of = 70;
        view
    }

    /// [`shops_view_is_open`], and the view has asked shop's plugin
    /// something: the plugin's number of that request, which it serves
    /// while it sends ([`sends`]).
    fn a_view_asked(driver: &mut Driver, plugin: &Fake) -> u64 {
        let view = shops_view_is_open(driver);
        the_view_asks(driver, plugin, &view, 0)
    }

    /// One action of shop's own.
    fn pay() -> Vec<host::Action> {
        vec![host::Action {
            method: psibase_client_plugin::method!("pay"),
            data: vec![],
            service: None,
        }]
    }

    /// Shop's plugin sends a transaction of one action of its own while it
    /// serves its view's request `serving`, as its request `number`.
    /// (Nobody is asked: the app's own view asked its own plugin.)
    fn sends(driver: &mut Driver, plugin: &Fake, serving: u64, number: u64) {
        asks_host(
            driver,
            plugin,
            "shop",
            Some(serving),
            number,
            "submit",
            &(pay(),),
        );
    }

    /// As [`answered_within`], for a transaction: the driver runs until
    /// the plugin's request `number` is answered, OR UNTIL THE NODE GOT
    /// MORE sign-ins or more pushes than `most` allows (sign-ins, pushes),
    /// or the terminal's person is asked a question: then it ends at once
    /// and says which.
    async fn pushed_within(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        lines: &Lines,
        most: (usize, usize),
    ) -> std::result::Result<Vec<u8>, String> {
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(number).is_empty() && Instant::now() < end {
            if count(lines, LOGIN_LINE) > most.0 || pushes(lines) > most.1 {
                return Err("past the bound".to_string());
            }
            if driver.question(0).is_some() {
                return Err("a question is asked".to_string());
            }
            driver.step(Duration::from_millis(50)).await;
        }
        the_answer(plugin, number)
    }

    /// The block the receipt names that a plugin was answered its
    /// transaction with; or what it was told instead.
    fn the_block_of(
        answer: std::result::Result<Vec<u8>, String>,
    ) -> std::result::Result<Option<u32>, String> {
        let receipt: host::Applied =
            psio::from_pssz(&answer?).map_err(|_| "no receipt".to_string())?;
        Ok(receipt.block.map(|block| block.number))
    }

    /// RENEWED ONCE, AND THE TRANSACTION APPLIED. Shop's plugin sends a
    /// transaction; it is signed and pushed for block 70 with the token
    /// the session began with, and the node does not try it: 401, for want
    /// of a session. The host signs in again, ONCE, and pushes THE SAME
    /// BYTES once more, for the same block, with the token the node gave;
    /// the node applies it and the plugin has its receipt. Nothing was
    /// signed a second time (the node was asked for a head twice: for the
    /// transaction, and for the sign-in); this client and the home's file
    /// hold the new token; what this client reads from now on is of the
    /// receipt's block or later (it reads its own writes); nobody is asked
    /// and no terminal is led anywhere. THE FAULT: the plugin told "not
    /// tried" (no renewal); the second push with the token the node
    /// refused; other bytes pushed, or for no block; a receipt whose block
    /// the session does not keep.
    #[tokio::test]
    async fn a_transaction_not_tried_for_want_of_a_session_is_pushed_once_more_as_signed_after_one_renewal(
    ) {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, home, played) =
            a_session_at_its_node("push-renewed", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        let serving = a_view_asked(&mut driver, &plugin);
        sends(&mut driver, &plugin, serving, 60);
        let receipt = pushed_within(&mut driver, &plugin, 60, &lines, (1, 2)).await;
        let renewed = Some(FIRST_GIVEN.to_string());
        assert_eq!(
            (
                the_block_of(receipt),
                count(&lines, LOGIN_LINE),
                the_pushes_went_with(&played),
                count(&lines, PUSH_LINE),
                count(&lines, HEAD_LINE),
                driver.node.token.get(),
                Session::load(&Home(home.0.clone())).token,
                driver.floor(None),
                led_to(&driver)
            ),
            (
                Ok(Some(70)),
                1,
                (went_with(&[OLD, FIRST_GIVEN]), true),
                2,
                2,
                renewed.clone(),
                renewed,
                70,
                (false, false, false)
            )
        );
    }

    /// NOT TWICE. The node gives a token at the sign-in and does not try
    /// the transaction pushed again with it either: for want of a session,
    /// once more. THE RENEWAL DID NOT HELP: the plugin is told that the
    /// network no longer takes the sign-in AND THAT NOTHING WAS APPLIED,
    /// the terminal is led to the sign-in, two pushes of the same bytes
    /// and no more, one sign-in. And the stop stands: the next refused
    /// read goes out once and is told, with nothing signed. THE FAULT: a
    /// transaction pushed, or signed in for, as often as the node does not
    /// try it; a refusal that stops nothing, so that the next read signs
    /// in again or goes out once more.
    #[tokio::test]
    async fn a_transaction_not_tried_again_after_the_renewal_is_told_and_the_renewals_stop() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("push-not-twice", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        let serving = a_view_asked(&mut driver, &plugin);
        sends(&mut driver, &plugin, serving, 60);
        let pushed = (
            pushed_within(&mut driver, &plugin, 60, &lines, (1, 2)).await,
            led_to(&driver),
            count(&lines, LOGIN_LINE),
            the_pushes_went_with(&played),
        );
        reads(&mut driver, &plugin, 1, "query");
        let read = (
            answered_within(&mut driver, &plugin, 1, &lines, (1, 1)).await,
            count(&lines, LOGIN_LINE),
            count(&lines, READ_LINE),
        );
        assert_eq!(
            (pushed, read),
            (
                (
                    Err(PUSH_NOT_TAKEN.to_string()),
                    (false, false, true),
                    1,
                    (went_with(&[OLD, FIRST_GIVEN]), true)
                ),
                (Err(NOT_TAKEN.to_string()), 1, 1)
            )
        );
    }

    /// A REFUSED SIGN-IN LEADS TO THE SIGN-IN SCREEN, for a transaction
    /// too. The node answers the renewal's sign-in "Login failed". The
    /// plugin is told that the key was replaced AND THAT NOTHING WAS
    /// APPLIED, the terminal is told so, the transaction was pushed once,
    /// and the token is as it was. THE FAULT: the plugin told
    /// `not-signed-in`; the key's sentence without what became of the
    /// transaction.
    #[tokio::test]
    async fn a_renewal_the_node_refuses_for_a_transaction_tells_that_the_key_was_replaced() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("push-refused", false, SignIn::Refuses, &takes, true).await;
        let lines = played.lines.clone();
        let serving = a_view_asked(&mut driver, &plugin);
        sends(&mut driver, &plugin, serving, 60);
        let told = pushed_within(&mut driver, &plugin, 60, &lines, (1, 1)).await;
        assert_eq!(
            (
                told,
                led_to(&driver),
                count(&lines, LOGIN_LINE),
                the_pushes_went_with(&played),
                driver.node.token.get()
            ),
            (
                Err(PUSH_REPLACED.to_string()),
                (false, true, false),
                1,
                (went_with(&[OLD]), true),
                Some(OLD.to_string())
            )
        );
    }

    /// A KEY LOCKED SINCE SIGNS NOTHING, AND NOBODY IS ASKED FOR IT. The
    /// transaction was signed while the key was open, and its push is at
    /// the node when the key is locked. The node does not try it, for want
    /// of a session. The plugin is told that the network no longer takes
    /// the sign-in and that nothing was applied; the terminal is led to
    /// the sign-in; its person is asked no question; the key is still
    /// locked; no sign-in was asked of the node and the transaction was
    /// pushed once. THE FAULT: the key's passphrase asked for; a sign-in
    /// tried with a locked key, and no terminal led.
    #[tokio::test]
    async fn with_the_key_locked_since_a_transaction_not_tried_signs_nothing_and_leads_to_the_sign_in(
    ) {
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_pushes_go(&[Push::Held]);
        let (mut driver, plugin, _home, mut played) =
            a_session_at_its_node("push-locked", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        let serving = a_view_asked(&mut driver, &plugin);
        sends(&mut driver, &plugin, serving, 60);
        let held = the_push_held_back(&mut driver, &mut played).await;
        let carried = carried_by(&held).map(str::to_string);
        // The key is locked now. (Locked and opened again with its
        // password, the vault holds no key open.)
        driver.vault.lock_now().unwrap();
        driver.vault.unlock_vault("a test's own password").unwrap();
        the_node_says(held, Push::NoSession).await;
        let told = pushed_within(&mut driver, &plugin, 60, &lines, (0, 1)).await;
        assert_eq!(
            (
                carried.as_deref(),
                told,
                led_to(&driver),
                driver.vault.is_unlocked("alice"),
                count(&lines, LOGIN_LINE),
                pushes(&lines)
            ),
            (
                Some(OLD),
                Err(PUSH_NOT_TAKEN.to_string()),
                (false, false, true),
                false,
                0,
                1
            )
        );
    }

    /// ONLY "NOT TRIED" WITH THE STATUS 401 IS THE SIGN-IN'S, AND ONLY
    /// WHERE THERE IS A SIGN-IN TO RENEW. The node does not try a
    /// transaction because its head did not get to the block (409, "Not
    /// tried"); it refuses a push 401 in words that do not say "not
    /// tried"; and it answers "not tried, for want of a session" to a push
    /// that carried no token at all. Each is told as it always was (not
    /// tried, in the node's words; sent, and not known what became of it),
    /// pushed once, with no sign-in and nobody led. THE FAULT: a sign-in
    /// for any "not tried"; for any 401; a session with nothing to renew
    /// told that its sign-in ended.
    #[tokio::test]
    async fn a_transaction_not_tried_for_another_reason_or_refused_401_in_other_words_makes_no_sign_in(
    ) {
        let not_tried = |words: &str| {
            let said = format!(
                "the node did not try the transaction, so nothing was applied. The node's words: {words}"
            );
            failure(kind::HOST, said)
        };
        let cases = [
            ("push-too-late", Push::TooLate, true, not_tried(TOO_LATE)),
            (
                "push-401-other-words",
                Push::Unauthorized,
                true,
                failure(
                    kind::UNKNOWN_OUTCOME,
                    "the node refused the transaction (401 Unauthorized): sign-in required",
                ),
            ),
            (
                "push-no-token",
                Push::NoSession,
                false,
                not_tried(NO_SESSION),
            ),
        ];
        let (mut found, mut wanted) = (Vec::new(), Vec::new());
        for (name, how, with_a_token, told) in cases {
            let takes = Takes::of(&[GIVEN]);
            takes.the_next_pushes_go(&[how]);
            let (mut driver, plugin, _home, played) =
                a_session_at_its_node(name, false, SignIn::Gives, &takes, true).await;
            if !with_a_token {
                driver.node.token.set(None);
            }
            let serving = a_view_asked(&mut driver, &plugin);
            sends(&mut driver, &plugin, serving, 60);
            found.push((
                pushed_within(&mut driver, &plugin, 60, &played.lines, (0, 1)).await,
                count(&played.lines, LOGIN_LINE),
                the_pushes_went_with(&played).0,
                led_to(&driver),
            ));
            wanted.push((
                Err(told),
                0,
                vec![with_a_token.then(|| OLD.to_string())],
                (false, false, false),
            ));
        }
        assert_eq!(found, wanted);
    }

    /// ONE SIGN-IN FOR A READ AND A TRANSACTION REFUSED TOGETHER. A read
    /// and a pushed transaction are at the node with the token it no
    /// longer takes; the node refuses both. The host signs in ONCE between
    /// them; the read is sent again and answered, the same bytes are
    /// pushed again and applied. THE FAULT: a sign-in for each.
    #[tokio::test]
    async fn a_read_and_a_transaction_refused_together_are_renewed_for_by_one_sign_in_between_them()
    {
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_reads_go(&[Then::Held]);
        takes.the_next_pushes_go(&[Push::Held]);
        let (mut driver, plugin, _home, mut played) =
            a_session_at_its_node("push-and-read", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        let serving = a_view_asked(&mut driver, &plugin);
        reads(&mut driver, &plugin, 1, "query");
        let read = the_read_held_back(&mut driver, &mut played).await;
        sends(&mut driver, &plugin, serving, 60);
        let push = the_push_held_back(&mut driver, &mut played).await;
        let carried = (
            carried_by(&read).map(str::to_string),
            carried_by(&push).map(str::to_string),
        );
        // The node refuses both now.
        let_go(read, false).await;
        the_node_says(push, Push::NoSession).await;
        let answers = (
            answered_within(&mut driver, &plugin, 1, &lines, (1, 2)).await,
            the_block_of(pushed_within(&mut driver, &plugin, 60, &lines, (1, 2)).await),
        );
        let old = Some(OLD.to_string());
        assert_eq!(
            (
                carried,
                answers,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
                the_pushes_went_with(&played)
            ),
            (
                (old.clone(), old),
                (Ok(psio::to_pssz(&ANSWER.to_vec())), Ok(Some(70))),
                1,
                2,
                (went_with(&[OLD, FIRST_GIVEN]), true)
            )
        );
    }

    /// A TRANSACTION THE NODE TRIES SAYS NOTHING OF THE TOKEN, SO IT LIFTS
    /// NO STOP. (A node tries a transaction on its signatures whatever
    /// token the push carries, once its head is at the block named.) After
    /// a renewal that did not help, a transaction goes out with the given
    /// token; while it is at the node another terminal of the home renews
    /// the sign-in. The node does not try it, for want of a session: under
    /// the stop it is pushed once more with the other terminal's token,
    /// which a send may try, and the node applies it. THE STOP STANDS: the
    /// node takes that token for no read, and the next refused read goes
    /// out once and is told, with nothing signed. THE FAULT: the stop
    /// lifted by a push's answer, as it is by a read's, so that this
    /// process signs in again on a node that takes no token.
    #[tokio::test]
    async fn a_transaction_the_node_tries_on_its_send_again_does_not_lift_what_a_renewal_stopped() {
        let takes = Takes::of(&[]);
        takes.the_next_pushes_go(&[Push::Held, Push::Applied]);
        let (mut driver, plugin, home, mut played) =
            a_session_at_its_node("push-lifts-nothing", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        let serving = a_view_asked(&mut driver, &plugin);
        reads(&mut driver, &plugin, 1, "query");
        let stopped = answered_within(&mut driver, &plugin, 1, &lines, (1, 2)).await;
        sends(&mut driver, &plugin, serving, 60);
        let held = the_push_held_back(&mut driver, &mut played).await;
        let carried = carried_by(&held).map(str::to_string);
        // Another terminal of the home renewed the sign-in (the number it had).
        the_home_says(&home, "another-terminals", 4);
        the_node_says(held, Push::NoSession).await;
        let pushed = (
            the_block_of(pushed_within(&mut driver, &plugin, 60, &lines, (1, 2)).await),
            the_pushes_went_with(&played),
        );
        reads(&mut driver, &plugin, 2, "query");
        let after = (
            answered_within(&mut driver, &plugin, 2, &lines, (1, 3)).await,
            count(&lines, LOGIN_LINE),
            count(&lines, READ_LINE),
        );
        let told = Err(NOT_TAKEN.to_string());
        assert_eq!(
            (stopped, carried.as_deref(), pushed, after),
            (
                told.clone(),
                Some(FIRST_GIVEN),
                (
                    Ok(Some(70)),
                    (went_with(&[FIRST_GIVEN, "another-terminals"]), true)
                ),
                (told, 1, 3)
            )
        );
    }

    /// NO SECOND SIGN-IN BEFORE THE VERDICT, FOR A TRANSACTION TOO; AND
    /// ONLY ITS REFUSAL IS A VERDICT. The read sent again with the given
    /// token is held back by the node for the whole test: no verdict yet.
    /// A transaction goes out with that token and is not tried, for want
    /// of a session. NOTHING IS SIGNED FOR IT: the same bytes are pushed
    /// once more with the same token, twice in all. Not tried again, for
    /// want of a session: THE RENEWAL DID NOT HELP; the plugin is told,
    /// the terminal is led, and the next refused read is told at once.
    /// Tried and applied: the plugin has its receipt, AND THERE IS STILL
    /// NO VERDICT: the next read refused with the token goes out once
    /// more and is answered, with nothing signed. One sign-in in all,
    /// either way. THE FAULT: a second sign-in for a transaction refused
    /// before the verdict; a tried push taken for "the node takes the
    /// token", so that the next refused read signs in again.
    #[tokio::test]
    async fn before_the_verdict_a_transaction_not_tried_is_pushed_once_more_and_only_its_refusal_is_a_verdict(
    ) {
        use Then::{Answered, Held, Refused};
        let mut found = Vec::new();
        for (name, once_more) in [
            ("push-before-verdict-refused", Push::NoSession),
            ("push-before-verdict-tried", Push::Applied),
        ] {
            let takes = Takes::of(&[]);
            takes.the_next_reads_go(&[Refused, Held, Refused, Answered]);
            takes.the_next_pushes_go(&[Push::NoSession, once_more]);
            let (mut driver, plugin, _home, mut played) =
                a_session_at_its_node(name, false, SignIn::Gives, &takes, true).await;
            let lines = played.lines.clone();
            let serving = a_view_asked(&mut driver, &plugin);
            reads(&mut driver, &plugin, 1, "query");
            let held = the_read_held_back(&mut driver, &mut played).await;
            sends(&mut driver, &plugin, serving, 60);
            let pushed = (
                the_block_of(pushed_within(&mut driver, &plugin, 60, &lines, (1, 2)).await),
                the_pushes_went_with(&played),
                led_to(&driver),
            );
            reads(&mut driver, &plugin, 2, "query");
            let read = (
                answered_within(&mut driver, &plugin, 2, &lines, (1, 4)).await,
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
            );
            found.push((carried_by(&held).map(str::to_string), pushed, read));
        }
        let given = Some(FIRST_GIVEN.to_string());
        let twice = (went_with(&[FIRST_GIVEN, FIRST_GIVEN]), true);
        assert_eq!(
            found,
            [
                (
                    given.clone(),
                    (
                        Err(PUSH_NOT_TAKEN.to_string()),
                        twice.clone(),
                        (false, false, true)
                    ),
                    (Err(NOT_TAKEN.to_string()), 1, 3)
                ),
                (
                    given,
                    (Ok(Some(70)), twice, (false, false, false)),
                    (Ok(psio::to_pssz(&ANSWER.to_vec())), 1, 4)
                )
            ]
        );
    }

    /// A TRANSACTION IS NOT TRIED FOR THE TOKEN IT WENT WITH, whatever the
    /// session holds when the node says so. While a push is at the node
    /// with the token the session began with, another terminal's renewal
    /// is taken at a look (the holder has its token, which the node
    /// takes). The node does not try the push, for want of a session: of
    /// the token it carried, not of the one held now. So the same bytes
    /// are pushed again with the one held now and applied, and NOTHING IS
    /// SIGNED. THE FAULT: the refusal taken as one of the token held when
    /// it comes, so that a token never tried is taken for refused and this
    /// process signs in for nothing.
    #[tokio::test]
    async fn a_transaction_is_not_tried_for_the_token_it_went_with_not_for_the_one_held_by_then() {
        let takes = Takes::of(&["another-terminals"]);
        takes.the_next_pushes_go(&[Push::Held]);
        let (mut driver, plugin, home, mut played) =
            a_session_at_its_node("push-went-with", false, SignIn::Gives, &takes, true).await;
        let lines = played.lines.clone();
        let serving = a_view_asked(&mut driver, &plugin);
        sends(&mut driver, &plugin, serving, 60);
        let held = the_push_held_back(&mut driver, &mut played).await;
        let carried = carried_by(&held).map(str::to_string);
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        the_node_says(held, Push::NoSession).await;
        let receipt = pushed_within(&mut driver, &plugin, 60, &lines, (0, 2)).await;
        assert_eq!(
            (
                over,
                carried.as_deref(),
                the_block_of(receipt),
                count(&lines, LOGIN_LINE),
                the_pushes_went_with(&played)
            ),
            (
                false,
                Some(OLD),
                Ok(Some(70)),
                0,
                (went_with(&[OLD, "another-terminals"]), true)
            )
        );
    }

    /// ONE SENT IN THE BACKGROUND IS TOLD TO ITS PERSON ONCE, AT ITS END,
    /// whichever way it ends. Shop's plugin sends a transaction of its own
    /// accord, under the switch its person turned on; the node does not
    /// try it, for want of a session, and the host renews the sign-in:
    /// NOBODY IS TOLD YET. Pushed again and applied: the plugin has its
    /// receipt and the person is told that it was applied, once. Not tried
    /// again: the plugin is told that the sign-in is no longer taken and
    /// the person that it was not applied, once. THE FAULT: an end reached
    /// through the renewal that its person is never told of.
    #[tokio::test]
    async fn one_sent_in_the_background_and_not_tried_for_the_sign_in_is_told_to_its_person_once_at_its_end(
    ) {
        let mut found = Vec::new();
        for (name, taken) in [("push-bg-applied", true), ("push-bg-ended", false)] {
            let given: &[&str] = if taken { &[GIVEN] } else { &[] };
            let takes = Takes::of(given);
            let (mut driver, plugin, _home, played) =
                a_session_at_its_node(name, false, SignIn::Gives, &takes, true).await;
            let lines = played.lines.clone();
            let _view = shops_view_is_open(&mut driver);
            driver.terminal(0).can_present = true;
            crate::background::Switches::of(&driver.home, &driver.chain, &driver.user)
                .set("shop", true, Some("Pay the rent when it is due"), 1)
                .unwrap();
            let unasked = (pay(), "pay the rent".to_string());
            asks_host(
                &mut driver,
                &plugin,
                "shop",
                None,
                60,
                "submit_under",
                &unasked,
            );
            let answer =
                the_block_of(pushed_within(&mut driver, &plugin, 60, &lines, (1, 2)).await);
            let told: Vec<_> = driver.terminal(0).acted.drain(..).collect();
            found.push((answer, told, count(&lines, LOGIN_LINE), pushes(&lines)));
        }
        let told = |became: &str| crate::background::Told {
            host: format!("shop sent a background transaction. {became}"),
            app_says: "shop says: pay the rent".to_string(),
        };
        assert_eq!(
            found,
            [
                (Ok(Some(70)), vec![told("It was applied.")], 1, 2),
                (
                    Err(PUSH_NOT_TAKEN.to_string()),
                    vec![told("It was not applied.")],
                    1,
                    2
                )
            ]
        );
    }

    // -----------------------------------------------------------------
    // A query on the event socket

    /// What a test's node got on an event socket.
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Got {
        /// A connection's first message: who is asking (the token it named).
        Hello(Option<String>),
        /// A query: its subscription's number, and the token its message
        /// named.
        Query(u32, Option<String>),
        /// The subscriptions of these services, let go of.
        LetGo(Vec<String>),
        /// Anything else.
        Other,
    }

    impl Got {
        fn hello(token: &str) -> Got {
            Got::Hello(Some(token.to_string()))
        }
        fn query(sub: u32, token: &str) -> Got {
            Got::Query(sub, Some(token.to_string()))
        }
        fn let_go(service: &str) -> Got {
            Got::LetGo(vec![service.to_string()])
        }
    }

    /// What a test has of its node's event sockets, played
    /// ([`the_sockets_are_played`]).
    struct Sockets {
        /// What the node got, in the order it came, each with its
        /// connection (0: the first a client opened).
        got: std::sync::Arc<std::sync::Mutex<Vec<(usize, Got)>>>,
        /// Where at its service each query went (the door there), in the
        /// order the node got them.
        went_to: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        /// What the test said of the node's next queries.
        next: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<(u16, &'static str)>>>,
        /// What the test has the node say on the connection that lives.
        say: tokio::sync::mpsc::UnboundedSender<Message>,
        /// The connection whose first message the node holds unjudged
        /// until the test says (0: the first a client opened), and the
        /// test's word for it.
        hold: std::sync::Arc<std::sync::Mutex<Option<usize>>>,
        judge: std::sync::Arc<tokio::sync::Notify>,
    }

    impl Sockets {
        /// What the node got on its event sockets, in the order it came.
        fn got(&self) -> Vec<(usize, Got)> {
            self.got.lock().unwrap().clone()
        }

        /// The queries among it: each with its connection, its
        /// subscription's number and the token its message named.
        fn queries(&self) -> Vec<(usize, u32, Option<String>)> {
            let queries = self.got().into_iter().filter_map(|(connection, got)| {
                let Got::Query(sub, token) = got else {
                    return None;
                };
                Some((connection, sub, token))
            });
            queries.collect()
        }

        /// Where at its service each query went, in the order the node got
        /// them.
        fn went_to(&self) -> Vec<String> {
            self.went_to.lock().unwrap().clone()
        }

        /// THE NEXT QUERIES THE NODE GETS, in the order it gets them, are
        /// answered with the status and the words `said`, whatever token
        /// each names: a service's own word. The queries after them by
        /// the token again.
        fn the_next_queries_get(&self, said: &[(u16, &'static str)]) {
            *self.next.lock().unwrap() = said.iter().copied().collect();
        }

        /// The node says `message` on the connection that lives.
        fn says(&self, message: Message) {
            let _ = self.say.send(message);
        }

        /// THE NODE HOLDS THE FIRST MESSAGE OF ITS CONNECTION `connection`
        /// UNJUDGED (0: the first a client opened): it has the message,
        /// and says nothing until the test says
        /// ([`Sockets::judges_it_now`]).
        fn holds_the_first_message_of(&self, connection: usize) {
            *self.hold.lock().unwrap() = Some(connection);
        }

        /// The node judges the first message it held, by what it takes NOW.
        fn judges_it_now(&self) {
            self.judge.notify_one();
        }
    }

    /// A query as [`Sockets::queries`] tells it: on the first connection,
    /// under the number `sub`, naming `token`.
    fn asked(sub: u32, token: &str) -> (usize, u32, Option<String>) {
        (0, sub, Some(token.to_string()))
    }

    /// THE NODE'S END OF EVERY EVENT SOCKET OF A TEST IS PLAYED, as far as
    /// these tests go as a node's event service plays it. A connection's
    /// first message (the hello) is answered that its subscription was
    /// taken, at block 67, where it names no token or one the node takes
    /// (`takes`, as the test says THEN); ONE THAT NAMES A TOKEN THE NODE
    /// DOES NOT TAKE IS CLOSED 4401 ([`closes_4401`]), nothing of it
    /// applied. A QUERY is answered at block 68: [`ANSWER`] where its message
    /// names a token the node takes (`takes`, as the test says THEN); and
    /// where not, status 401, `invalid_token`, WITH THE SOCKET LEFT OPEN
    /// and every other subscription on it as it was. Or with the status
    /// and the words the test said for its next queries
    /// ([`Sockets::the_next_queries_get`]). Whatever else comes is taken
    /// and not answered. One connection is played at a time, in the order
    /// they were opened: the next when the one before is over. A first
    /// message the test said to hold is judged when the test says
    /// ([`Sockets::holds_the_first_message_of`]).
    fn the_sockets_are_played(played: &mut Played, takes: &Takes) -> Sockets {
        use futures_util::{SinkExt, StreamExt};
        let (_, none) = tokio::sync::mpsc::unbounded_channel();
        let mut sockets = std::mem::replace(&mut played.sockets, none);
        let (say, mut said) = tokio::sync::mpsc::unbounded_channel::<Message>();
        let node = Sockets {
            got: Default::default(),
            went_to: Default::default(),
            next: Default::default(),
            say,
            hold: Default::default(),
            judge: Default::default(),
        };
        let (got, next, takes) = (node.got.clone(), node.next.clone(), takes.clone());
        let (hold, judge) = (node.hold.clone(), node.judge.clone());
        let went_to = node.went_to.clone();
        tokio::spawn(async move {
            let mut connection = 0;
            while let Some(mut socket) = sockets.recv().await {
                // (What a client sends after the node's close is not looked at.)
                let (mut first, mut closed) = (true, false);
                loop {
                    // (From the client: Ok. From the test, to be said: Err.)
                    let came = tokio::select! {
                        message = socket.next() => Ok(message),
                        message = said.recv() => Err(message),
                    };
                    let message = match came {
                        Ok(Some(Ok(message))) if message.is_binary() && !closed => {
                            message.into_data()
                        }
                        Ok(Some(Ok(_))) => continue,
                        Ok(_) => break,
                        Err(Some(message)) => {
                            closed |= message.is_close();
                            if socket.send(message).await.is_err() {
                                break;
                            }
                            continue;
                        }
                        Err(None) => return,
                    };
                    let Some((token, query, let_go)) = events::tests::what_a_message_asks(&message)
                    else {
                        continue;
                    };
                    let hello = first && query.is_none();
                    first = false;
                    let what = match query {
                        Some(sub) => Got::Query(sub, token.clone()),
                        None if hello => Got::Hello(token.clone()),
                        None if !let_go.is_empty() => Got::LetGo(let_go),
                        None => Got::Other,
                    };
                    got.lock().unwrap().push((connection, what));
                    if let Some(door) = events::tests::where_its_query_goes(&message) {
                        went_to.lock().unwrap().push(door);
                    }
                    // (A first message the test has the node hold: the node
                    // has it, and judges it when the test says.)
                    let held = hello && *hold.lock().unwrap() == Some(connection);
                    if held {
                        judge.notified().await;
                    }
                    let answer = match query {
                        Some(sub) => {
                            let said = next.lock().unwrap().pop_front();
                            let (status, body) = match said {
                                Some((status, words)) => (status, words.as_bytes()),
                                None if takes.takes(&token) => (200, ANSWER),
                                None => (401, &b"invalid_token"[..]),
                            };
                            Some(events::tests::nodes_answer(sub, 68, status, body))
                        }
                        None if hello && token.is_some() && !takes.takes(&token) => {
                            Some(closes_4401())
                        }
                        None if hello => Some(events::tests::nodes_subscribed(67)),
                        None => None,
                    };
                    if let Some(answer) = answer {
                        closed |= answer.is_close();
                        if socket.send(answer).await.is_err() {
                            break;
                        }
                    }
                }
                connection += 1;
            }
        });
        node
    }

    /// A node's close of an event socket for the token it does not take:
    /// the code 4401, and the node's word with it.
    fn closes_4401() -> Message {
        events::tests::nodes_close(4401, "invalid_token")
    }

    /// THE DRIVER OPENS ITS EVENT SOCKET and runs until the node got the
    /// connection's hello.
    async fn the_socket_is_opened(driver: &mut Driver, node: &Sockets) {
        driver.events_socket();
        let end = Instant::now() + Duration::from_secs(60);
        while node.got().is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
    }

    /// As [`a_session_at_its_node`], for a session the driver noted, WITH
    /// THE NODE'S EVENT SOCKETS PLAYED ([`the_sockets_are_played`]) AND THE
    /// DRIVER'S OPEN: the node got its hello, which named the token the
    /// session began with. (A test whose node is to take that token no
    /// longer says so after this: the connection was made while it did.)
    async fn a_session_with_its_socket(
        name: &str,
        locked: bool,
        sign_in: SignIn,
        takes: &Takes,
    ) -> (Driver, Fake, OwnHome, Played, Sockets) {
        let (mut driver, plugin, home, played, node) =
            a_session_before_its_socket(name, locked, sign_in, takes).await;
        the_socket_is_opened(&mut driver, &node).await;
        (driver, plugin, home, played, node)
    }

    /// As [`a_session_with_its_socket`], THE DRIVER'S SOCKET NOT OPENED
    /// YET: the test says what the node takes when it is.
    async fn a_session_before_its_socket(
        name: &str,
        locked: bool,
        sign_in: SignIn,
        takes: &Takes,
    ) -> (Driver, Fake, OwnHome, Played, Sockets) {
        let (driver, plugin, home, mut played) =
            a_session_at_its_node(name, locked, sign_in, takes, true).await;
        let node = the_sockets_are_played(&mut played, takes);
        (driver, plugin, home, played, node)
    }

    /// A GUEST'S SESSION at such a node, its event sockets played and the
    /// driver's not opened yet: nobody is signed in, and the node client
    /// holds a guest's token ([`A_GUESTS`]). With shop's plugin.
    async fn a_guests_session(
        name: &str,
        sign_in: SignIn,
        takes: &Takes,
    ) -> (Driver, Fake, OwnHome, Played, Sockets) {
        let dir = std::env::temp_dir().join(format!(
            "psicl-driver-test-{}-renewal-{name}",
            std::process::id()
        ));
        let (mut driver, plugin, home) = a_driver_at(dir, false, "", "shop");
        let (mut node, mut played) =
            a_node_that_no_longer_takes_the_token(Vec::new(), sign_in, takes.clone()).await;
        node.token = driver.node.token.clone();
        node.token.set(Some(A_GUESTS.to_string()));
        driver.node = node;
        let sockets = the_sockets_are_played(&mut played, takes);
        (driver, plugin, home, played, sockets)
    }

    /// The tokens the connections' first messages named, in the order the
    /// node got them.
    fn hellos(node: &Sockets) -> Vec<Option<String>> {
        let hellos = node.got().into_iter().filter_map(|(_, got)| match got {
            Got::Hello(token) => Some(token),
            _ => None,
        });
        hellos.collect()
    }

    /// As [`hellos`] tells them: connections whose first messages named
    /// `tokens`, in that order.
    fn named(tokens: &[&str]) -> Vec<Option<String>> {
        tokens.iter().map(|token| Some(token.to_string())).collect()
    }

    /// A plugin follows the chain's head, as its request `number`: a
    /// subscription the host answers itself, with nothing asked of the node.
    fn follows_the_head(driver: &mut Driver, plugin: &Fake, app: &str, number: u64) {
        let head = host::Query {
            content_type: host::HEAD.to_string(),
            body: Vec::new(),
        };
        asks_host(driver, plugin, app, None, number, "subscribe", &(head,));
    }

    /// THE DRIVER RUNS UNTIL `is` holds of it, or until the node got more
    /// sign-ins (an account's and a guest's together) or more connections
    /// than `most` allows (sign-ins, connections). Whether it came to hold.
    async fn until(
        driver: &mut Driver,
        played: &Played,
        node: &Sockets,
        most: (usize, usize),
        is: impl Fn(&Driver) -> bool,
    ) -> bool {
        let end = Instant::now() + Duration::from_secs(60);
        while !is(driver) && Instant::now() < end {
            let logins = count(&played.lines, LOGIN_LINE) + count(&played.lines, GUEST_LINE);
            if logins > most.0 || hellos(node).len() > most.1 {
                return false;
            }
            driver.step(Duration::from_millis(50)).await;
        }
        is(driver)
    }

    /// The event socket rests: it is closed for the sign-in, no sign-in
    /// is being made, and the screen says "not live".
    fn rests(driver: &Driver) -> bool {
        driver.renewal.closed.is_some()
            && driver.renewal.waiting.is_empty()
            && matches!(driver.connection, events::Connection::NotLive(_))
    }

    /// The event socket lives.
    fn lives(driver: &Driver) -> bool {
        driver.connection == events::Connection::Live
    }

    /// What the screen says of the event socket where it is not live.
    fn not_live(driver: &Driver) -> Option<&str> {
        match &driver.connection {
            events::Connection::NotLive(why) => Some(why.as_str()),
            _ => None,
        }
    }

    /// ANOTHER APP'S PLUGIN in the driver's broker: bank's.
    fn banks_plugin(driver: &mut Driver) -> Fake {
        let bank = Fake::default();
        assert!(driver.broker.add_plugin("bank", Box::new(bank.clone())));
        driver.settle();
        bank
    }

    /// THE NODE ANSWERS A SIGN-IN IT HELD BACK ([`SignIn::Held`]): with the
    /// token `alices-renewed-1`. (Where the node came to hold none, nothing.)
    async fn the_sign_in_is_given(held: Option<(HeldBack, Option<String>)>) {
        if let Some((held, _)) = held {
            held.answered(a_sign_ins_answer(GIVEN, 1)).await
        }
    }

    /// What a subscription is told whose connection the node closed 4401
    /// after it was answered: the code alone, never the node's words.
    const CLOSED_4401: &str = "lost: the node closed the connection (4401)";

    /// `app`'s plugin subscribes to a query of its own service, as its
    /// request `number`.
    fn subscribes(driver: &mut Driver, plugin: &Fake, app: &str, number: u64) {
        asks_host(
            driver,
            plugin,
            app,
            None,
            number,
            "subscribe",
            &(a_query(),),
        );
    }

    /// ONE THING A PLUGIN'S SUBSCRIPTION WAS TOLD: an update (its block,
    /// its answer where it has one, its events), or its end, in the
    /// failure's words whole.
    type Told = std::result::Result<(u32, Option<Vec<u8>>, Vec<Vec<u8>>), String>;

    /// A subscription's first answer, as the node of these tests gives
    /// it: [`ANSWER`], read at block 68, and no events.
    fn the_first_answer() -> Told {
        Ok((68, Some(ANSWER.to_vec()), Vec::new()))
    }

    /// What the plugin's subscription `number` was told, in the order it
    /// came, as it stands now.
    fn what_it_was_told(plugin: &Fake, number: u64) -> Vec<Told> {
        let told = plugin.replies(number).into_iter().map(|(how, said)| {
            if how == ERROR {
                return Err(psio::from_pssz::<String>(&said).unwrap_or_default());
            }
            psio::from_pssz::<host::Update>(&said)
                .map(|update| (update.block, update.answer, update.events))
                .map_err(|_| "what it was told is no update".to_string())
        });
        told.collect()
    }

    /// THE DRIVER RUNS UNTIL THE PLUGIN'S SUBSCRIPTION `number` WAS TOLD
    /// `things` THINGS: what it was told, in the order it came. OR UNTIL
    /// THE NODE GOT MORE sign-ins, or more queries on its event sockets,
    /// than `most` allows (sign-ins, queries): then it ends at once, with
    /// "past the bound" after what the subscription was told by then.
    async fn told(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        things: usize,
        played: &Played,
        node: &Sockets,
        most: (usize, usize),
    ) -> Vec<Told> {
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(number).len() < things && Instant::now() < end {
            if count(&played.lines, LOGIN_LINE) > most.0 || node.queries().len() > most.1 {
                let mut told = what_it_was_told(plugin, number);
                told.push(Err("past the bound".to_string()));
                return told;
            }
            driver.step(Duration::from_millis(50)).await;
        }
        what_it_was_told(plugin, number)
    }

    /// THE DRIVER RUNS UNTIL THE NODE GOT `things` MESSAGES on its event
    /// sockets in all (what a client sends is with the node a moment after
    /// the client was told to send it): all the node got by then, in the
    /// order it came.
    async fn the_node_got(driver: &mut Driver, node: &Sockets, things: usize) -> Vec<(usize, Got)> {
        let end = Instant::now() + Duration::from_secs(60);
        while node.got().len() < things && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        node.got()
    }

    /// THE DRIVER RUNS UNTIL A SIGN-IN OF ITS RENEWAL IS UNDER WAY: begun,
    /// on its thread, and its answer not yet with the driver. Whether one
    /// came to be. NOTHING RUNS BETWEEN THE REFUSAL THAT BEGAN IT AND THIS
    /// RETURN, and the node that is to answer it is played on the test's
    /// own thread: so the sign-in has not got anywhere yet, and what the
    /// test does next comes before its answer.
    async fn a_sign_in_is_under_way(driver: &mut Driver) -> bool {
        let end = Instant::now() + Duration::from_secs(60);
        while driver.renewal.waiting.is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        !driver.renewal.waiting.is_empty()
    }

    /// THE DRIVER RUNS UNTIL THE SIGN-IN UNDER WAY HAS ITS ANSWER, and
    /// what waited for it was sent again or told: the token the session
    /// holds then.
    async fn the_sign_in_is_over(driver: &mut Driver) -> Option<String> {
        let end = Instant::now() + Duration::from_secs(60);
        while !driver.renewal.waiting.is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        driver.node.token.get()
    }

    /// How many subscriptions of `app` came to nothing by the host's
    /// count: its next ones are held for a moment of the person's in it,
    /// and the wait before that moment is as long as the count says. None:
    /// none did, and its next goes out at once.
    fn held_back(driver: &Driver, app: &str) -> Option<u32> {
        driver.failed_subs.get(app).map(|failed| failed.count)
    }

    /// THE HOME'S SESSION FILE SAYS ANOTHER ACCOUNT: `user`, signed in on
    /// the tests' network with a key of that name, by the sign-in
    /// `number`, with `token`.
    fn the_home_says_of(home: &OwnHome, user: &str, token: &str, number: u64) {
        Session {
            api: Some("http://psibase.localhost:1/".to_string()),
            chain: Some("c0ffee".to_string()),
            user: Some(user.to_string()),
            token: Some(token.to_string()),
            key: Some(user.to_string()),
            sign_in: Some(number),
            ..Session::default()
        }
        .save(&Home(home.0.clone()))
        .unwrap();
    }

    /// EVERY QUERY NAMES THE TOKEN THE SESSION HOLDS WHEN IT IS SENT. The
    /// socket's connection named the token the session began with, and
    /// bank's query names it too. Another terminal of the home renews the
    /// sign-in and the look takes its token: shop's query, asked after,
    /// names THAT one, ON THE SAME CONNECTION, and is answered. Nothing is
    /// signed. THE FAULT: a query that names no token, which the node
    /// asks as the connection's first message said, whatever was renewed
    /// since.
    #[tokio::test]
    async fn every_query_on_the_event_socket_names_the_token_the_session_holds_then() {
        let takes = Takes::of(&[OLD, "another-terminals"]);
        let (mut driver, plugin, home, played, node) =
            a_session_with_its_socket("q-names", false, SignIn::Gives, &takes).await;
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (0, 1)).await;
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 2)).await;
        assert_eq!(
            (
                banks,
                over,
                shops,
                node.got(),
                count(&played.lines, LOGIN_LINE)
            ),
            (
                vec![the_first_answer()],
                false,
                vec![the_first_answer()],
                vec![
                    (0, Got::hello(OLD)),
                    (0, Got::query(1, OLD)),
                    (0, Got::query(2, "another-terminals"))
                ],
                0
            )
        );
    }

    /// A QUERY THE NODE ANSWERS 401 IS ASKED AGAIN AFTER ONE QUIET RENEWAL,
    /// ON THE SAME CONNECTION. Bank's subscription lives: it was answered
    /// while the node took the session's token. That token's time ends,
    /// and shop's query, which names it, is answered 401. The host signs
    /// in again, once, and asks the same query again under the same
    /// number, with the token the node gave. Shop's plugin has ONE update,
    /// its answer, and is told nothing else; nobody is led anywhere; the
    /// home's file has the new token and the number of the sign-in it had.
    /// No second connection is made, and bank's subscription is not
    /// touched: an event of bank's that the node says after reaches bank's
    /// plugin. THE FAULT: the plugin told `refused` (401), as before; the
    /// query asked again as a new subscription, which ends its own; the
    /// socket made anew for the renewal, which ends every subscription
    /// that lives on it.
    #[tokio::test]
    async fn a_query_the_node_answers_401_is_asked_again_once_after_one_quiet_renewal() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, home, played, node) =
            a_session_with_its_socket("q-renewed", false, SignIn::Gives, &takes).await;
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let lives = told(&mut driver, &bank, 1, 1, &played, &node, (0, 1)).await;
        // The token's time is over.
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 3)).await;
        // An event of bank's, in the block after.
        node.says(events::tests::nodes_events(
            1,
            69,
            1_800_000_069,
            &[b"paid"],
        ));
        let banks = told(&mut driver, &bank, 1, 2, &played, &node, (1, 3)).await;
        let file = Session::load(&Home(home.0.clone()));
        let renewed = Some("alices-renewed-1".to_string());
        assert_eq!(
            (
                lives,
                shops,
                what_it_was_told(&plugin, 1),
                banks,
                node.got(),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                driver.node.token.get(),
                (file.token, file.sign_in)
            ),
            (
                vec![the_first_answer()],
                vec![the_first_answer()],
                vec![the_first_answer()],
                vec![the_first_answer(), Ok((69, None, vec![b"paid".to_vec()]))],
                vec![
                    (0, Got::hello(OLD)),
                    (0, Got::query(1, OLD)),
                    (0, Got::query(2, OLD)),
                    (0, Got::query(2, "alices-renewed-1"))
                ],
                1,
                (false, false, false),
                renewed.clone(),
                (renewed, Some(4))
            )
        );
    }

    /// A QUERY REFUSED AGAIN AFTER THE RENEWAL IS TOLD, AND THE RENEWALS
    /// STOP. The node takes no token. Shop's query is answered 401; the
    /// host signs in, once, and asks it again with the token the node
    /// gave; that is answered 401 too. The plugin is told that the network
    /// no longer takes the sign-in, and the terminal is told so (which
    /// brings up its sign-in screen). THE NEXT REFUSED QUERY IS TOLD AT
    /// ONCE (bank's: another app's goes out at once): it is asked once and
    /// nothing is signed. THE FAULT: a query asked again as often as the
    /// node refuses it.
    #[tokio::test]
    async fn a_query_refused_again_after_the_renewal_is_told_and_the_renewals_stop() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("q-no-help", false, SignIn::Gives, &takes).await;
        takes.now(&[]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 2)).await;
        let first = (shops, led_to(&driver), count(&played.lines, LOGIN_LINE));
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (1, 3)).await;
        let next = (banks, led_to(&driver), count(&played.lines, LOGIN_LINE));
        let ended = (vec![Err(NOT_TAKEN.to_string())], (false, false, true), 1);
        assert_eq!(
            (first, next, node.queries()),
            (
                ended.clone(),
                ended,
                vec![
                    asked(1, OLD),
                    asked(1, "alices-renewed-1"),
                    asked(2, "alices-renewed-1")
                ]
            )
        );
    }

    /// A TOKEN OF THE HOME'S FILE THAT THE NODE DOES NOT TAKE EITHER IS NO
    /// END FOR A QUERY: this process has signed nothing yet. Another
    /// terminal renewed the sign-in a while ago, and that token's time is
    /// over too. The query is asked with the token it had (401), again
    /// with the file's (401); THEN THIS PROCESS SIGNS IN, ONCE, and the
    /// query is asked a third time and answered. Nobody is led anywhere.
    /// THE FAULT: the plugin told `not-signed-in` for what one sign-in
    /// mends.
    #[tokio::test]
    async fn a_query_refused_with_the_files_token_is_renewed_for_by_one_sign_in_and_answered() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, home, played, node) =
            a_session_with_its_socket("q-the-files", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        the_home_says(&home, "another-terminals", 4);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 3)).await;
        assert_eq!(
            (
                shops,
                node.queries(),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                driver.node.token.get().as_deref()
            ),
            (
                vec![the_first_answer()],
                vec![
                    asked(1, OLD),
                    asked(1, "another-terminals"),
                    asked(1, "alices-renewed-1")
                ],
                1,
                (false, false, false),
                Some("alices-renewed-1")
            )
        );
    }

    /// WITH THE KEY LOCKED A REFUSED QUERY SIGNS NOTHING, AND NOBODY IS
    /// ASKED FOR IT. The plugin is told that the network no longer takes
    /// the sign-in; the terminal is told so (which brings up its sign-in
    /// screen); its person is asked no question; the key is still locked;
    /// the node was asked nothing a signing begins with (no head) and for
    /// no sign-in; and the query went once. THE FAULT: a sign-in tried
    /// with a key that is locked, and no terminal led to the sign-in.
    #[tokio::test]
    async fn with_a_locked_key_a_refused_query_signs_nothing_and_the_terminal_leads_to_the_sign_in()
    {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("q-locked", true, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 1)).await;
        assert_eq!(
            (
                shops,
                led_to(&driver),
                driver.vault.is_unlocked("alice"),
                count(&played.lines, HEAD_LINE),
                count(&played.lines, LOGIN_LINE),
                node.queries()
            ),
            (
                vec![Err(NOT_TAKEN.to_string())],
                (false, false, true),
                false,
                0,
                0,
                vec![asked(1, OLD)]
            )
        );
    }

    /// ONLY A 401 IS THE SIGN-IN'S. A query the node answers 403, and one
    /// it answers 500, are told as refused, with the status and the
    /// answer's words, as before: nothing is signed, nothing is asked
    /// again and nobody is led anywhere. AND THE NODE IS TOLD TO LET GO OF
    /// EACH, right after its query: a node keeps the subscription of a
    /// query it made, whatever it answered, so the client ends it there by
    /// a message of its own. THE FAULT: every answer that is no success
    /// taken for the sign-in's, and signed in for; a subscription that was
    /// refused left at the node, which keeps it.
    #[tokio::test]
    async fn a_query_refused_403_or_500_is_told_as_refused_and_makes_no_sign_in() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("q-own-words", false, SignIn::Gives, &takes).await;
        node.the_next_queries_get(&[(403, "not yours"), (500, "the service failed")]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 1)).await;
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (0, 2)).await;
        // (The hello, and for each app its query and its let-go.)
        let got = the_node_got(&mut driver, &node, 5).await;
        assert_eq!(
            (
                shops,
                banks,
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                got
            ),
            (
                vec![Err(
                    "refused: the node refused the query (403): not yours".to_string()
                )],
                vec![Err(
                    "refused: the node refused the query (500): the service failed".to_string()
                )],
                0,
                (false, false, false),
                vec![
                    (0, Got::hello(OLD)),
                    (0, Got::query(1, OLD)),
                    (0, Got::let_go("shop")),
                    (0, Got::query(2, OLD)),
                    (0, Got::let_go("bank"))
                ]
            )
        );
    }

    /// A QUERY ANSWERED ON ITS ASK AGAIN IS THE VERDICT ON THE TOKEN IT
    /// NAMED, as a read's answer is. Shop's query is refused, the host
    /// signs in, and the query asked again with the token the node gave is
    /// answered: the node takes that token. When ITS time is over, a read
    /// refused with it IS RENEWED FOR, by one new sign-in, and answered.
    /// THE FAULT: no verdict from the query's answer, so that the read is
    /// sent once more with the same token, refused, and ends in the stop
    /// and the sign-in screen, where a renewal mends it.
    #[tokio::test]
    async fn a_query_answered_on_its_ask_again_is_the_verdict_on_the_token_it_named() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("q-verdict", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 2)).await;
        // That token's time is over in its turn; the node takes the next.
        takes.now(&["alices-renewed-2"]);
        reads(&mut driver, &plugin, 2, "query");
        let read = answered_within(&mut driver, &plugin, 2, &played.lines, (2, 2)).await;
        assert_eq!(
            (
                shops,
                read,
                count(&played.lines, LOGIN_LINE),
                led_to(&driver)
            ),
            (
                vec![the_first_answer()],
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                2,
                (false, false, false)
            )
        );
    }

    /// ONE SIGN-IN FOR A READ AND A QUERY REFUSED TOGETHER. A read is at
    /// the node, unanswered, when shop's query is answered 401 and the
    /// sign-in begins. The node then answers the read 401 too, WHILE THE
    /// SIGN-IN IS UNDER WAY: the read waits for that sign-in with the
    /// query. ONE sign-in is made; each is sent again once, and each is
    /// answered. THE FAULT: a sign-in for each of them.
    #[tokio::test]
    async fn a_read_and_a_query_refused_together_are_renewed_for_by_one_sign_in_between_them() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_with_its_socket("q-together", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        takes.the_next_reads_go(&[Then::Held]);
        reads(&mut driver, &plugin, 1, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        subscribes(&mut driver, &plugin, "shop", 2);
        let under_way = a_sign_in_is_under_way(&mut driver).await;
        let_go(held, false).await;
        let read = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        let shops = told(&mut driver, &plugin, 2, 1, &played, &node, (1, 2)).await;
        assert_eq!(
            (
                under_way,
                read,
                shops,
                count(&played.lines, LOGIN_LINE),
                count(&played.lines, READ_LINE),
                node.queries()
            ),
            (
                true,
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                vec![the_first_answer()],
                1,
                2,
                vec![asked(1, OLD), asked(1, "alices-renewed-1")]
            )
        );
    }

    /// A SUBSCRIPTION ITS PLUGIN LET GO OF WHILE THE SIGN-IN WAS MADE IS
    /// NOT ASKED AGAIN. Shop's query is answered 401 and the sign-in
    /// begins; the plugin lets go of the subscription; the sign-in has its
    /// answer. Nothing is asked for that subscription: what the node gets
    /// next on the socket is bank's query, asked after, with the token the
    /// node gave. And shop's plugin was told nothing of it. THE FAULT: the
    /// query asked again for a subscription nobody holds.
    #[tokio::test]
    async fn a_subscription_let_go_of_while_the_sign_in_is_made_is_not_asked_again() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("q-let-go", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let under_way = a_sign_in_is_under_way(&mut driver).await;
        asks_host(&mut driver, &plugin, "shop", None, 0, CANCEL, &1u64);
        let holds = the_sign_in_is_over(&mut driver).await;
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (1, 2)).await;
        assert_eq!(
            (
                under_way,
                holds.as_deref(),
                banks,
                what_it_was_told(&plugin, 1),
                node.got(),
                count(&played.lines, LOGIN_LINE)
            ),
            (
                true,
                Some("alices-renewed-1"),
                vec![the_first_answer()],
                vec![],
                vec![
                    (0, Got::hello(OLD)),
                    (0, Got::query(1, OLD)),
                    (0, Got::let_go("shop")),
                    (0, Got::query(2, "alices-renewed-1"))
                ],
                1
            )
        );
    }

    /// A RENEWAL THE NODE REFUSES TELLS A SUBSCRIPTION THAT THE KEY WAS
    /// REPLACED. Shop's query is answered 401, and the node answers the
    /// renewal's sign-in "Login failed". The plugin is told that the key
    /// was replaced, in a read's words; the terminal is told so (which
    /// brings up its sign-in screen); the query went once; and the app's
    /// next subscription is held for the person's next moment in it, as
    /// after any that came to nothing. THE FAULT: a subscription told in a
    /// transaction's words (that nothing was applied); one that ends in
    /// the sign-in and is asked for again as fast as its plugin asks.
    #[tokio::test]
    async fn a_renewal_the_node_refuses_tells_a_subscription_that_the_key_was_replaced() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("q-replaced", false, SignIn::Refuses, &takes).await;
        takes.now(&[]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 1)).await;
        assert_eq!(
            (
                shops,
                led_to(&driver),
                count(&played.lines, LOGIN_LINE),
                node.queries(),
                held_back(&driver, "shop")
            ),
            (
                vec![Err(REPLACED.to_string())],
                (false, true, false),
                1,
                vec![asked(1, OLD)],
                Some(1)
            )
        );
    }

    /// A RENEWAL THAT COULD NOT BE MADE TELLS THE SUBSCRIPTION, LETS GO OF
    /// IT AT THE NODE, AND IS TRIED AGAIN AT THE NEXT REFUSED QUERY. The
    /// node answers the renewal's sign-in with a failure of its own (503).
    /// Shop's plugin is told that the network no longer takes the sign-in,
    /// and the socket lets go of shop's subscription: it is not asked for
    /// again when the socket next connects, with nobody there to be told.
    /// No terminal is led anywhere and the token is as it was. Bank's
    /// query, refused after, makes a sign-in again. THE FAULT: a
    /// subscription told in a transaction's words; one that ended and is
    /// still the socket's.
    #[tokio::test]
    async fn a_renewal_that_could_not_be_made_tells_the_subscription_and_lets_go_of_it() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("q-not-made", false, SignIn::Fails, &takes).await;
        takes.now(&[]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 1)).await;
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (2, 2)).await;
        // (What the node got up to bank's query: what came for shop's
        // subscription came before it.)
        let got: Vec<(usize, Got)> = node.got().into_iter().take(4).collect();
        assert_eq!(
            (
                shops,
                banks,
                led_to(&driver),
                count(&played.lines, LOGIN_LINE),
                driver.node.token.get().as_deref(),
                got
            ),
            (
                vec![Err(NOT_TAKEN.to_string())],
                vec![Err(NOT_TAKEN.to_string())],
                (false, false, false),
                2,
                Some(OLD),
                vec![
                    (0, Got::hello(OLD)),
                    (0, Got::query(1, OLD)),
                    (0, Got::let_go("shop")),
                    (0, Got::query(2, OLD))
                ]
            )
        );
    }

    /// WHERE THERE IS NO SIGN-IN TO RENEW A REFUSED QUERY IS TOLD, AND
    /// NOTHING IS SIGNED. The session names no key. Shop's query, which
    /// named the session's token, is answered 401: its plugin is told that
    /// the network no longer takes the sign-in, in a read's words; no
    /// sign-in is made, though the node would give one; no terminal is led
    /// anywhere; the query went once; and the app's next subscription is
    /// held for the person's next moment in it. THE FAULT: a subscription
    /// with nothing to renew told in a transaction's words (that nothing
    /// was applied).
    #[tokio::test]
    async fn a_query_refused_where_the_session_names_no_key_is_told_and_nothing_is_signed() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("q-no-key", false, SignIn::Gives, &takes).await;
        driver.key = None;
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 1)).await;
        assert_eq!(
            (
                shops,
                led_to(&driver),
                count(&played.lines, LOGIN_LINE),
                node.queries(),
                held_back(&driver, "shop")
            ),
            (
                vec![Err(NOT_TAKEN.to_string())],
                (false, false, false),
                0,
                vec![asked(1, OLD)],
                Some(1)
            )
        );
    }

    /// A RENEWAL THE NODE REFUSES LEADS TO THE SIGN-IN THOUGH THE
    /// SUBSCRIPTION IT WAS MADE FOR WAS LET GO OF MEANWHILE. Shop's query
    /// is answered 401 and the sign-in begins; the plugin lets go of the
    /// subscription; the node answers the sign-in "Login failed". Nobody
    /// holds a call that could be told, and the key was replaced all the
    /// same: the terminal is told so (which brings up its sign-in screen),
    /// as where a read waited for the sign-in. One sign-in was made. THE
    /// FAULT: the node's word on the key dropped with the subscription,
    /// and the terminal left as it was.
    #[tokio::test]
    async fn a_refused_renewal_leads_to_the_sign_in_though_its_subscription_was_let_go_of() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, played, _node) =
            a_session_with_its_socket("q-let-go-replaced", false, SignIn::Refuses, &takes).await;
        takes.now(&[]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let under_way = a_sign_in_is_under_way(&mut driver).await;
        asks_host(&mut driver, &plugin, "shop", None, 0, CANCEL, &1u64);
        the_sign_in_is_over(&mut driver).await;
        assert_eq!(
            (under_way, led_to(&driver), count(&played.lines, LOGIN_LINE)),
            (true, (false, true, false), 1)
        );
    }

    /// A QUERY NEVER NAMES A TOKEN OF ANOTHER ACCOUNT THAN THE SESSION'S.
    /// A query's token becomes the socket's own at the node, so the one
    /// holder a query reads must only ever hold a token of the account the
    /// connection was made for. This session is alice's, with her key,
    /// and the home's file says BOB's sign-in (which the driver noted).
    /// Another terminal renews bob's sign-in: the look ends nothing, takes
    /// nothing, and alice's query names her own token. THE FAULT: the
    /// file's token taken by the look whoever it is of, and named to the
    /// node on alice's socket.
    #[tokio::test]
    async fn a_query_never_names_a_token_of_another_account_than_the_sessions() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, home, mut played) =
            a_session_at_its_node("q-guard", false, SignIn::Gives, &takes, false).await;
        the_home_says_of(&home, "bob", "bobs-session", 9);
        driver.note_session();
        let node = the_sockets_are_played(&mut played, &takes);
        the_socket_is_opened(&mut driver, &node).await;
        the_home_says_of(&home, "bob", "bobs-renewed", 9);
        let over = driver.look_at_session();
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 1)).await;
        assert_eq!(
            (over, driver.node.token.get().as_deref(), shops, node.got()),
            (
                false,
                Some(OLD),
                vec![the_first_answer()],
                vec![(0, Got::hello(OLD)), (0, Got::query(1, OLD))]
            )
        );
    }

    // -----------------------------------------------------------------
    // The event socket's connection

    /// A CONNECTION THE NODE CLOSES 4401 IS MADE AGAIN AFTER ONE QUIET
    /// RENEWAL. The session's token is no longer taken when the socket
    /// first connects: its first message names it, and the node closes the
    /// connection 4401. The host signs in again, once, and the socket
    /// connects with the token the node gave. Shop's subscription, asked
    /// for meanwhile, is asked on that connection and has ONE update, its
    /// answer; its plugin is told nothing else, nobody is led anywhere and
    /// the screen says "live". THE NODE GETS TWO CONNECTIONS AND NO MORE:
    /// the token it closed one for is not presented again. THE FAULT: a
    /// 4401 taken for an ordinary lost connection, which is made again
    /// with the same token, by the clock, for as long as the terminal
    /// runs, each time ending every subscription on it.
    #[tokio::test]
    async fn a_connection_closed_4401_is_made_again_once_after_one_quiet_renewal() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-renewed", false, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 1)).await;
        assert_eq!(
            (
                shops,
                hellos(&node),
                node.queries(),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                lives(&driver)
            ),
            (
                vec![the_first_answer()],
                named(&[OLD, "alices-renewed-1"]),
                vec![(1, 1, Some("alices-renewed-1".to_string()))],
                1,
                (false, false, false),
                true
            )
        );
    }

    /// A CONNECTION CLOSED 4401 AGAIN FOR THE TOKEN THE RENEWAL GAVE: THE
    /// RENEWAL DID NOT HELP, AND THE SOCKET RESTS. The node takes no token.
    /// The first connection is closed 4401, the host signs in, once, and
    /// the connection made with the token given is closed 4401 too. Shop's
    /// plugin is told that the network no longer takes the sign-in, the
    /// terminal is told so (which brings up its sign-in screen), and the
    /// screen says "not live" with that sentence. NO CLOCK CONNECTS AGAIN:
    /// bank's subscription, asked for at rest, is told at once, with no
    /// further connection and nothing signed. WHAT MOVES THE SOCKET IS
    /// ANOTHER TOKEN: another terminal of the home renews the sign-in, the
    /// look takes its token, and the socket connects with it THEN, with no
    /// subscription asked for, and lives. One sign-in in all. THE FAULT: a
    /// socket that signs in, or connects, for as long as the node closes
    /// it, or whenever a plugin subscribes; a socket that stays closed
    /// when the session holds a token the node takes.
    #[tokio::test]
    async fn a_connection_closed_again_for_the_token_given_rests_until_the_session_holds_another() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, home, played, node) =
            a_session_before_its_socket("h-no-help", false, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 0)).await;
        let first = (
            shops,
            led_to(&driver),
            not_live(&driver).map(str::to_string),
            hellos(&node),
        );
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (1, 0)).await;
        let at_rest = (banks, rests(&driver), hellos(&node).len());
        // Another terminal's renewal, which the node takes.
        takes.now(&["another-terminals"]);
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        let woken = until(&mut driver, &played, &node, (1, 3), lives).await;
        let ended = vec![Err(NOT_TAKEN.to_string())];
        assert_eq!(
            (
                first,
                at_rest,
                (over, woken),
                hellos(&node),
                count(&played.lines, LOGIN_LINE)
            ),
            (
                (
                    ended.clone(),
                    (false, false, true),
                    Some(NOT_TAKEN.to_string()),
                    named(&[OLD, "alices-renewed-1"])
                ),
                (ended, true, 2),
                (false, true),
                named(&[OLD, "alices-renewed-1", "another-terminals"]),
                1
            )
        );
    }

    /// A TOKEN OF THE HOME'S FILE THAT THE NODE DOES NOT TAKE EITHER IS NO
    /// END FOR THE CONNECTION: this process has signed nothing yet. Another
    /// terminal renewed the sign-in a while ago, and that token's time is
    /// over too. The connection is made with the token the session had
    /// (4401), again with the file's (4401); THEN THIS PROCESS SIGNS IN,
    /// ONCE, and the third connection lives. Shop's plugin has its answer
    /// and nobody is led anywhere. THE FAULT: a socket at rest, and its
    /// plugin told `not-signed-in`, for what one sign-in mends.
    #[tokio::test]
    async fn a_connection_closed_for_the_files_token_too_is_renewed_for_by_one_sign_in() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, home, played, node) =
            a_session_before_its_socket("h-the-files", false, SignIn::Gives, &takes).await;
        the_home_says(&home, "another-terminals", 4);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 1)).await;
        assert_eq!(
            (
                shops,
                hellos(&node),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                lives(&driver)
            ),
            (
                vec![the_first_answer()],
                named(&[OLD, "another-terminals", "alices-renewed-1"]),
                1,
                (false, false, false),
                true
            )
        );
    }

    /// WITH THE KEY LOCKED A CLOSED CONNECTION SIGNS NOTHING, NOBODY IS
    /// ASKED FOR IT, AND THE SOCKET RESTS UNTIL A SUBSCRIPTION CAN RENEW.
    /// Shop's plugin is told that the network no longer takes the sign-in;
    /// the terminal is told so (which brings up its sign-in screen); the
    /// key is still locked; the node was asked nothing a signing begins
    /// with (no head) and for no sign-in, and got one connection. Then the
    /// key is opened, and bank subscribes: THAT moves the socket. The host
    /// signs in, once, the socket connects with the token given, and
    /// bank's plugin has its answer. Shop's subscription ended when the
    /// socket came to rest: nothing is asked for it on that connection.
    /// THE FAULT: a sign-in tried with a key that is locked; a socket that
    /// connects again with the token it was closed for when a plugin
    /// subscribes; one that stays closed for good; a subscription that
    /// ended and is asked for again with nobody there to be told.
    #[tokio::test]
    async fn with_a_locked_key_a_closed_connection_signs_nothing_and_rests_until_a_subscription_renews(
    ) {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-locked", true, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 0)).await;
        let locked = (
            shops,
            led_to(&driver),
            rests(&driver),
            driver.vault.is_unlocked("alice"),
            count(&played.lines, HEAD_LINE),
            count(&played.lines, LOGIN_LINE),
            hellos(&node),
        );
        driver.vault.unlock("alice", "a passphrase").unwrap();
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (1, 2)).await;
        assert_eq!(
            (
                locked,
                banks,
                count(&played.lines, LOGIN_LINE),
                hellos(&node),
                node.queries(),
                lives(&driver)
            ),
            (
                (
                    vec![Err(NOT_TAKEN.to_string())],
                    (false, false, true),
                    true,
                    false,
                    0,
                    0,
                    named(&[OLD])
                ),
                vec![the_first_answer()],
                1,
                named(&[OLD, "alices-renewed-1"]),
                vec![(1, 2, Some("alices-renewed-1".to_string()))],
                true
            )
        );
    }

    /// A CONNECTION IS NOT MADE ONCE MORE WITH A TOKEN THAT HAS NO VERDICT
    /// YET: THE CLOSE IS THE VERDICT. A read was refused, the host signed
    /// in, and the read sent again with the token given is at the node,
    /// unanswered: nothing is known of that token. The socket connects
    /// with it, and the node closes the connection 4401. A read refused so
    /// would go once more; a 4401 is the
    /// node's word on the token and on nothing else: THE RENEWAL DID NOT
    /// HELP, at once. No second connection is made with that token and
    /// nothing more is signed; shop's plugin is told, the terminal is led
    /// to the sign-in and the socket rests. THE FAULT: the token presented
    /// again to a node that closed a connection for it; a second sign-in
    /// where the first gave a token the node closes connections for.
    #[tokio::test]
    async fn a_connection_closed_for_a_token_with_no_verdict_yet_is_the_verdict_at_once() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_before_its_socket("h-no-verdict", false, SignIn::Gives, &takes).await;
        takes.the_next_reads_go(&[Then::Refused, Then::Held]);
        reads(&mut driver, &plugin, 1, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        subscribes(&mut driver, &plugin, "shop", 2);
        let shops = told(&mut driver, &plugin, 2, 1, &played, &node, (1, 0)).await;
        assert_eq!(
            (
                carried_by(&held),
                shops,
                hellos(&node),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                rests(&driver)
            ),
            (
                Some("alices-renewed-1"),
                vec![Err(NOT_TAKEN.to_string())],
                named(&["alices-renewed-1"]),
                1,
                (false, false, true),
                true
            )
        );
    }

    /// THE NODE'S FIRST MESSAGE ON A CONNECTION MADE AGAIN IS THE VERDICT
    /// ON THE TOKEN THAT CONNECTION NAMED, as a read's answer is. The
    /// first connection is closed 4401, the host signs in, and the
    /// connection made with the token given lives: the node takes that
    /// token. When ITS time is over, a read refused with it IS RENEWED
    /// FOR, by one new sign-in, and answered. THE FAULT: no verdict from
    /// the connection, so that the read is sent once more with the same
    /// token, refused, and ends in the stop and the sign-in screen, where
    /// a renewal mends it.
    #[tokio::test]
    async fn the_first_message_on_a_connection_made_again_is_the_verdict_on_the_token_it_named() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-verdict", false, SignIn::Gives, &takes).await;
        follows_the_head(&mut driver, &plugin, "shop", 1);
        let live = until(&mut driver, &played, &node, (1, 2), lives).await;
        // That token's time is over in its turn; the node takes the next.
        takes.now(&["alices-renewed-2"]);
        reads(&mut driver, &plugin, 2, "query");
        let read = answered_within(&mut driver, &plugin, 2, &played.lines, (2, 2)).await;
        assert_eq!(
            (
                live,
                read,
                count(&played.lines, LOGIN_LINE),
                led_to(&driver)
            ),
            (
                true,
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                2,
                (false, false, false)
            )
        );
    }

    /// A CONNECTION THAT LIVED WITH THE TOKEN GIVEN AND IS CLOSED 4401
    /// LATER IS A FIRST REFUSAL, RENEWED FOR BY ONE NEW SIGN-IN. The first
    /// connection is closed 4401, the host signs in, and the connection
    /// made with the token given lives: shop's plugin has its answer. When
    /// THAT token's time is over the node closes the connection 4401. The
    /// node took the token once: this is its honest end, and no renewal
    /// that did not help. The host signs in anew, once, and the socket
    /// connects with the next token and lives; nobody is led anywhere, and
    /// shop's subscription, which was answered, is told that the
    /// connection was closed. THE FAULT: the close taken for the node's
    /// word on the renewal that made the connection, long since answered:
    /// the stop and the sign-in screen, where a renewal mends it.
    #[tokio::test]
    async fn a_connection_that_lived_with_the_token_given_is_renewed_for_anew_when_it_is_closed() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-anew", false, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 1)).await;
        // That token's time is over in its turn; the node takes the next.
        takes.now(&["alices-renewed-2"]);
        node.says(closes_4401());
        let moved = until(&mut driver, &played, &node, (2, 3), |driver| {
            rests(driver) || (lives(driver) && hellos(&node).len() == 3)
        })
        .await;
        assert_eq!(
            (
                shops,
                (moved, lives(&driver)),
                hellos(&node),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                what_it_was_told(&plugin, 1)
            ),
            (
                vec![the_first_answer()],
                (true, true),
                named(&[OLD, "alices-renewed-1", "alices-renewed-2"]),
                2,
                (false, false, false),
                vec![the_first_answer(), Err(CLOSED_4401.to_string())]
            )
        );
    }

    /// A BRANCH SWITCH IS NO MATTER OF THE SIGN-IN. The chain went on from
    /// another branch, and the node closes the socket with an ordinary
    /// close, the code 1012: what it found of the token is not true of the
    /// chain any more, and nothing says that the token has ended. The
    /// socket connects again with the token the session holds, and lives.
    /// NO SIGN-IN IS MADE, nobody is led anywhere, the screen says nothing
    /// of it once the socket lives, and shop's subscription, which was
    /// answered, is told that the chain switched forks, as it is on a
    /// socket that lives. THE FAULT: the close read as the node's word on
    /// the token (as 4401 is), which signs in again for a token the node
    /// takes.
    #[tokio::test]
    async fn a_socket_closed_for_a_branch_switch_connects_again_and_no_sign_in_is_made() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("h-branch", false, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 1)).await;
        node.says(events::tests::nodes_close(1012, "branch switched"));
        let again = until(&mut driver, &played, &node, (0, 2), |driver| {
            lives(driver) && hellos(&node).len() == 2 && plugin.replies(1).len() == 2
        })
        .await;
        assert_eq!(
            (
                shops,
                again,
                hellos(&node),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                not_live(&driver),
                what_it_was_told(&plugin, 1)
            ),
            (
                vec![the_first_answer()],
                true,
                named(&[OLD, OLD]),
                0,
                (false, false, false),
                None,
                vec![
                    the_first_answer(),
                    Err("reset: the chain switched forks".to_string())
                ]
            )
        );
    }

    /// A 4401 ON A LIVING CONNECTION IS OF THE TOKEN THAT CONNECTION LAST
    /// NAMED THAT THE NODE TOOK, NOT OF THE ONE ITS FIRST MESSAGE NAMED.
    /// The connection was made with the token the session began with. That
    /// token's time ends: shop's query is answered 401, the host signs in,
    /// and the query, asked again ON THE SAME CONNECTION with the token
    /// given, is answered: the node holds the socket to THAT token from
    /// then on. When its time is over in its turn the node closes the
    /// connection 4401: the honest end of a token the node took, renewed
    /// for by ONE new sign-in. The socket connects with the next token and
    /// lives; nobody is led anywhere, and no connection is made with the
    /// token the close was for. THE FAULT: the close read as the node's
    /// word on the first message's token, long since replaced: the socket
    /// connects with the token given, as this process's own send again, is
    /// closed for it, and that is taken for a renewal that did not help:
    /// the stop and the sign-in screen, where one renewal mends it.
    #[tokio::test]
    async fn a_4401_is_of_the_token_the_connection_last_named_that_the_node_took() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("h-rebound", false, SignIn::Gives, &takes).await;
        // The token's time is over; the node takes the one it gives next.
        takes.now(&["alices-renewed-1"]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 2)).await;
        // That token's time is over in its turn; the node takes the next.
        takes.now(&["alices-renewed-2"]);
        node.says(closes_4401());
        let moved = until(&mut driver, &played, &node, (2, 2), |driver| {
            rests(driver) || (lives(driver) && hellos(&node).len() == 2)
        })
        .await;
        assert_eq!(
            (
                shops,
                node.queries(),
                (moved, lives(&driver)),
                hellos(&node),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                what_it_was_told(&plugin, 1)
            ),
            (
                vec![the_first_answer()],
                vec![asked(1, OLD), asked(1, "alices-renewed-1")],
                (true, true),
                named(&[OLD, "alices-renewed-2"]),
                2,
                (false, false, false),
                vec![the_first_answer(), Err(CLOSED_4401.to_string())]
            )
        );
    }

    /// A CONNECTION MADE AT THIS DRIVER'S WORD WITH THE TOKEN GIVEN AND
    /// CLOSED 4401 IS THE RENEWAL THAT DID NOT HELP, WHATEVER A READ WAS
    /// ANSWERED WITH THAT TOKEN MEANWHILE. The first connection is closed
    /// 4401 and the sign-in begins; a read, refused, waits for it too. The
    /// sign-in gives a token: the socket connects with it, and the read is
    /// sent again with it and ANSWERED, which is a verdict on that token.
    /// Then the node closes the connection 4401. That is no first refusal
    /// of a token whose time has ended: this process was given the token
    /// just now, and connected with it at its own word. NO SECOND SIGN-IN:
    /// the stop, shop's plugin told, the terminal led to the sign-in, the
    /// socket at rest. THE FAULT: the close taken for a first refusal and
    /// signed in for again: at a node that answers reads and closes the
    /// event socket, a sign-in for every connection, without end.
    #[tokio::test]
    async fn a_connection_made_with_the_token_given_and_closed_is_no_first_refusal() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_before_its_socket("h-own", false, SignIn::Held, &takes).await;
        node.holds_the_first_message_of(1);
        takes.the_next_reads_go(&[Then::Refused, Then::Answered]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let sign_in = the_read_held_back(&mut driver, &mut played).await;
        reads(&mut driver, &plugin, 2, "query");
        let both_wait = until(&mut driver, &played, &node, (1, 1), |driver| {
            driver.renewal.waiting.len() == 2
        })
        .await;
        the_sign_in_is_given(sign_in).await;
        let read = answered_within(&mut driver, &plugin, 2, &played.lines, (1, 2)).await;
        let connected = until(&mut driver, &played, &node, (1, 2), |_| {
            hellos(&node).len() == 2
        })
        .await;
        // The node closes the connection made with the token it gave.
        node.judges_it_now();
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 0)).await;
        assert_eq!(
            (
                (both_wait, connected),
                read,
                shops,
                hellos(&node),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                rests(&driver)
            ),
            (
                (true, true),
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                vec![Err(NOT_TAKEN.to_string())],
                named(&[OLD, "alices-renewed-1"]),
                1,
                (false, false, true),
                true
            )
        );
    }

    /// A CONNECTION THAT LIVED AND IS CLOSED 4401 WAITS FOR THE SIGN-IN
    /// THAT IS UNDER WAY, AND WHAT IT HAD ANSWERED IS OVER. Bank's
    /// subscription lives. The token's time ends: shop's query is answered
    /// 401 and the sign-in begins. Before the node answers it, the node
    /// closes the connection 4401. Bank's subscription is over, as at any
    /// drop, and is told so with the code alone, never the node's words;
    /// shop's, which had no answer yet, is kept and told nothing; the
    /// screen says "connecting", and nothing connects. Then the sign-in
    /// has its answer: ONE sign-in for the query and the connection
    /// together; the socket connects with the token given, and shop's
    /// query is asked there and answered. THE FAULT: a sign-in for the
    /// connection beside the one under way; an answered subscription left
    /// as it was, with its events lost, or asked for again with nobody
    /// told; a plugin shown the node's own text; a screen that says "live"
    /// of a socket that is closed.
    #[tokio::test]
    async fn a_living_connection_closed_4401_waits_for_the_sign_in_under_way() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_with_its_socket("h-lived", false, SignIn::Held, &takes).await;
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let lived = told(&mut driver, &bank, 1, 1, &played, &node, (0, 1)).await;
        let before = driver.connection.clone();
        // The token's time is over.
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let sign_in = the_read_held_back(&mut driver, &mut played).await;
        node.says(closes_4401());
        let closed = until(&mut driver, &played, &node, (1, 1), |driver| {
            driver.renewal.closed.is_some()
        })
        .await;
        let meanwhile = (
            driver.connection.clone(),
            hellos(&node).len(),
            what_it_was_told(&plugin, 1),
        );
        the_sign_in_is_given(sign_in).await;
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 3)).await;
        assert_eq!(
            (
                (lived, before, closed, meanwhile),
                shops,
                what_it_was_told(&bank, 1),
                hellos(&node),
                node.queries(),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver)
            ),
            (
                (
                    vec![the_first_answer()],
                    events::Connection::Live,
                    true,
                    (events::Connection::Connecting, 1, vec![])
                ),
                vec![the_first_answer()],
                vec![the_first_answer(), Err(CLOSED_4401.to_string())],
                named(&[OLD, "alices-renewed-1"]),
                vec![
                    asked(1, OLD),
                    asked(2, OLD),
                    (1, 2, Some("alices-renewed-1".to_string()))
                ],
                1,
                (false, false, false)
            )
        );
    }

    /// ONLY A SOCKET THAT IS CLOSED IS TOLD TO CONNECT. The first
    /// connection is closed 4401 and the sign-in begins; the node holds
    /// its answer back. Meanwhile another terminal of the home renews the
    /// sign-in: the look takes its token, the socket connects with it and
    /// lives, and shop's plugin has its answer. THEN the sign-in has its
    /// answer: the connection it was made for lives already, and nothing
    /// is connected for it. So when the file's token's time is over and
    /// the node closes the connection that named it, that is a FIRST
    /// refusal of a connection the socket made with another terminal's
    /// token: it is made again with the token this process was given, and
    /// lives. One sign-in; nobody is led anywhere. THE FAULT: the socket
    /// noted as "connected at this process's word with its own token"
    /// when it was not, so that the next close is taken for the renewal
    /// that did not help: the socket rests, with a token in hand that the
    /// node takes.
    #[tokio::test]
    async fn a_sign_in_that_ends_after_the_socket_connected_otherwise_connects_nothing() {
        let takes = Takes::of(&["another-terminals"]);
        let (mut driver, plugin, home, mut played, node) =
            a_session_before_its_socket("h-guard", false, SignIn::Held, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let sign_in = the_read_held_back(&mut driver, &mut played).await;
        // Another terminal's renewal meanwhile, which the node takes.
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 1)).await;
        the_sign_in_is_given(sign_in).await;
        let holds = the_sign_in_is_over(&mut driver).await;
        // The file's token's time is over.
        takes.now(&[GIVEN]);
        node.says(closes_4401());
        let moved = until(&mut driver, &played, &node, (1, 3), |driver| {
            rests(driver) || (lives(driver) && hellos(&node).len() == 3)
        })
        .await;
        assert_eq!(
            (
                (over, shops, holds.as_deref()),
                (moved, lives(&driver)),
                hellos(&node),
                what_it_was_told(&plugin, 1),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver)
            ),
            (
                (false, vec![the_first_answer()], Some("alices-renewed-1")),
                (true, true),
                named(&[OLD, "another-terminals", "alices-renewed-1"]),
                vec![the_first_answer(), Err(CLOSED_4401.to_string())],
                1,
                (false, false, false)
            )
        );
    }

    /// A RENEWAL THE NODE REFUSES FOR A CLOSED CONNECTION TELLS THAT THE
    /// KEY WAS REPLACED. The connection is closed 4401, and the node
    /// answers the renewal's sign-in "Login failed". Shop's plugin is told
    /// that the key was replaced; the terminal is told so (which brings up
    /// its sign-in screen); the screen says "not live" with that sentence;
    /// the node got one connection and one sign-in; and shop's next
    /// subscription is held for the person's next moment in it. THE FAULT:
    /// the node's word on the key dropped where it came for the
    /// connection, and the terminal left as it was.
    #[tokio::test]
    async fn a_renewal_the_node_refuses_for_a_closed_connection_tells_that_the_key_was_replaced() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-replaced", false, SignIn::Refuses, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 0)).await;
        assert_eq!(
            (
                shops,
                led_to(&driver),
                not_live(&driver),
                hellos(&node),
                count(&played.lines, LOGIN_LINE),
                held_back(&driver, "shop")
            ),
            (
                vec![Err(REPLACED.to_string())],
                (false, true, false),
                Some(REPLACED),
                named(&[OLD]),
                1,
                Some(1)
            )
        );
    }

    /// How many sign-ins were begun at the holder of the driver's token,
    /// as the holder counts them: one that is begun is counted before
    /// anything of it reaches the node.
    fn begun(driver: &Driver) -> u64 {
        driver.node.token.renewal(|_, shared| shared.sign_ins)
    }

    /// The driver's clock is `ms` further on; then A MOMENT of the
    /// person's in shop's view; then shop's plugin follows the chain's
    /// head, as its request `number`. How many sign-ins were begun by
    /// then ([`begun`]).
    fn a_moment_then_the_head(driver: &mut Driver, plugin: &Fake, ms: u64, number: u64) -> u64 {
        driver.ahead_ms += ms;
        driver.moment("shop");
        follows_the_head(driver, plugin, "shop", number);
        begun(driver)
    }

    /// A RENEWAL THAT COULD NOT BE MADE LEAVES THE SOCKET CLOSED, AND NO
    /// SUBSCRIPTION BEGINS ANOTHER BEFORE A MOMENT THAT COMES AFTER THE
    /// WAIT. The node answers the renewal's sign-in with a failure of its
    /// own (503). Shop's plugin is told that the network no longer takes
    /// the sign-in, and the socket rests: no terminal is led anywhere, the
    /// token is as it was, and NO CLOCK MAKES A SIGN-IN. A moment at once,
    /// inside the wait, and a subscription to the chain's head: no sign-in
    /// is begun. Bank's subscription, asked for after, is told the same,
    /// and none is begun for it. Two seconds on, a moment: the next
    /// subscription to the head begins one, and that fails too. THE WAIT
    /// IS LONGER THEN: a moment two seconds on lifts nothing, and one two
    /// seconds after that does. The node got one connection. THE FAULT: a
    /// sign-in begun by each subscription a plugin makes; a moment inside
    /// the wait that ends the stop; a wait that does not grow; a socket
    /// that never tries again; a subscription left with no word under the
    /// stop.
    #[tokio::test]
    async fn a_renewal_that_could_not_be_made_leaves_the_socket_closed_until_a_moment_after_the_wait(
    ) {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-not-made", false, SignIn::Fails, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 0)).await;
        let first = (shops, rests(&driver), count(&played.lines, LOGIN_LINE));
        let inside = a_moment_then_the_head(&mut driver, &plugin, 0, 2);
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (1, 0)).await;
        let under = (banks, begun(&driver));
        let second = a_moment_then_the_head(&mut driver, &plugin, 2000, 3);
        let failed = until(&mut driver, &played, &node, (2, 1), rests).await;
        let grown = a_moment_then_the_head(&mut driver, &plugin, 2000, 4);
        let third = a_moment_then_the_head(&mut driver, &plugin, 2000, 5);
        let failed_again = until(&mut driver, &played, &node, (3, 1), rests).await;
        let ended = vec![Err(NOT_TAKEN.to_string())];
        assert_eq!(
            (
                first,
                inside,
                under,
                (second, failed),
                grown,
                (third, failed_again),
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                hellos(&node),
                driver.node.token.get().as_deref()
            ),
            (
                (ended.clone(), true, 1),
                1,
                (ended, 1),
                (2, true),
                2,
                (3, true),
                3,
                (false, false, false),
                named(&[OLD]),
                Some(OLD)
            )
        );
    }

    /// THE STOP IS THE RESTING SOCKET'S: WHERE THE SOCKET CONNECTS IT IS
    /// OVER. The renewal's sign-in could not be made, and the socket
    /// rests. Another terminal of the home renews the sign-in: the look
    /// takes its token, the socket connects with it and lives. Then that
    /// token's time is over and the node closes the connection: this
    /// process signs in for it, with no moment of the person's in
    /// between. THE FAULT: the stop kept across a connection, so that the
    /// node's close of a later one is told with no sign-in tried.
    #[tokio::test]
    async fn the_stop_a_sign_in_that_could_not_be_made_left_is_over_where_the_socket_connects() {
        let takes = Takes::of(&["another-terminals"]);
        let (mut driver, plugin, home, played, node) =
            a_session_before_its_socket("h-not-made-live", false, SignIn::Fails, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 0)).await;
        // Another terminal's renewal, which the node takes.
        the_home_says(&home, "another-terminals", 4);
        let over = driver.look_at_session();
        let live = until(&mut driver, &played, &node, (1, 2), lives).await;
        // That token's time is over.
        takes.now(&[]);
        node.says(closes_4401());
        let rested = until(&mut driver, &played, &node, (2, 2), rests).await;
        assert_eq!(
            (
                (shops, over, live),
                rested,
                count(&played.lines, LOGIN_LINE),
                hellos(&node)
            ),
            (
                (vec![Err(NOT_TAKEN.to_string())], false, true),
                true,
                2,
                named(&[OLD, "another-terminals"])
            )
        );
    }

    /// THE NODE ANSWERS A SIGN-IN IT HELD BACK ([`SignIn::Held`]) with a
    /// failure of its own, which says nothing of the key; the driver runs
    /// until that sign-in is over. (Where the node came to hold none,
    /// nothing.)
    async fn the_sign_in_fails(driver: &mut Driver, held: Option<(HeldBack, Option<String>)>) {
        if let Some((held, _)) = held {
            held.answered(the_node_is_stopping()).await
        }
        the_sign_in_is_over(driver).await;
    }

    /// A SIGN-IN THAT IS MADE ENDS THE COUNT. The first sign-in for the
    /// closed connection could not be made. Two seconds on, a moment, and
    /// a subscription to the chain's head begins the second, which the
    /// node gives: the socket connects with its token and lives. Then that
    /// token's time is over, the node closes the connection, and the
    /// sign-in made for it could not be made either. THAT ONE IS THE FIRST
    /// AGAIN: a moment two seconds on, and the next subscription to the
    /// head begins one. THE FAULT: the count kept across a sign-in that
    /// was made, so that the wait after the next one that cannot be made
    /// is the doubled one.
    #[tokio::test]
    async fn a_sign_in_that_is_made_ends_the_count_of_those_that_could_not_be_made() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_before_its_socket("h-made-ends", false, SignIn::Held, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let first = the_read_held_back(&mut driver, &mut played).await;
        the_sign_in_fails(&mut driver, first).await;
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 0)).await;
        // After the wait: the second, which the node gives.
        let second = a_moment_then_the_head(&mut driver, &plugin, 2000, 2);
        let sign_in = the_read_held_back(&mut driver, &mut played).await;
        the_sign_in_is_given(sign_in).await;
        let live = until(&mut driver, &played, &node, (2, 2), lives).await;
        // That token's time is over; the third cannot be made.
        takes.now(&[]);
        node.says(closes_4401());
        let third = the_read_held_back(&mut driver, &mut played).await;
        the_sign_in_fails(&mut driver, third).await;
        let rested = (begun(&driver), rests(&driver));
        // The first wait again.
        let fourth = a_moment_then_the_head(&mut driver, &plugin, 2000, 3);
        // (The node holds that one too: it is answered, so that nothing
        // of the test's is left waiting at its end.)
        if fourth == 4 {
            let last = the_read_held_back(&mut driver, &mut played).await;
            the_sign_in_fails(&mut driver, last).await;
        }
        assert_eq!(
            (
                shops,
                (second, live),
                rested,
                fourth,
                count(&played.lines, LOGIN_LINE),
                hellos(&node)
            ),
            (
                vec![Err(NOT_TAKEN.to_string())],
                (2, true),
                (3, true),
                4,
                4,
                named(&[OLD, "alices-renewed-1"])
            )
        );
    }

    /// As [`a_session_before_its_socket`], her key open, AT A NODE THAT
    /// LISTENS ON A UNIX SOCKET in the test's home and binds no port
    /// ([`such_a_node`]). The home is a short folder of the test's own (a
    /// socket's path has a small bound), removed with it.
    async fn a_session_at_a_socket_before_its_socket(
        name: &str,
        sign_in: SignIn,
        takes: &Takes,
    ) -> (Driver, Fake, OwnHome, Played, Sockets) {
        let dir = format!("/tmp/psicl-ns-{}-{name}", std::process::id());
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::remove_dir_all(&dir);
        let (mut driver, plugin, home) = a_driver_at(dir, false, "alice", "shop");
        alice_can_sign(&mut driver, &home);
        let record = the_users_record(&driver);
        let socket = home.0.join("node");
        let (mut node, mut played) =
            such_a_node(Some(socket.as_path()), record, sign_in, takes.clone()).await;
        node.token = driver.node.token.clone();
        node.token.set(Some(OLD.to_string()));
        driver.node = node;
        the_home_says(&home, OLD, 4);
        driver.note_session();
        let sockets = the_sockets_are_played(&mut played, takes);
        (driver, plugin, home, played, sockets)
    }

    /// THE DRIVER RUNS UNTIL `things` THINGS OF ITS OWN WAIT FOR A
    /// SIGN-IN'S ANSWER: how many do then.
    async fn wait_for_the_sign_in(driver: &mut Driver, things: usize) -> usize {
        let end = Instant::now() + Duration::from_secs(60);
        while driver.renewal.waiting.len() < things && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        driver.renewal.waiting.len()
    }

    /// ONE SIGN-IN THAT COULD NOT BE MADE IS COUNTED ONCE FOR THE SOCKET,
    /// HOWEVER MANY SUBSCRIPTIONS WAITED FOR IT. The connection is closed
    /// 4401, and the sign-in made for it is with the node, unanswered.
    /// Meanwhile shop's plugin follows the chain's head and bank's plugin
    /// subscribes: each wants the socket, waits for that same sign-in, and
    /// begins no other. Then the node answers it with a failure of its
    /// own. Shop's subscription and bank's are told that the network no
    /// longer takes the sign-in, the record holds ONE, and THE WAIT IS THE
    /// FIRST ONE: a moment two seconds on, and the next subscription to
    /// the head begins the second sign-in. The node got one connection.
    /// THE FAULT: the one sign-in counted for each subscription that
    /// waited for it, so that the wait after it is a later, longer one.
    #[tokio::test]
    async fn a_sign_in_that_could_not_be_made_is_counted_once_however_many_subscriptions_waited() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_at_a_socket_before_its_socket("counted-once", SignIn::Held, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let first = the_read_held_back(&mut driver, &mut played).await;
        // Two more want the socket while that sign-in is made.
        follows_the_head(&mut driver, &plugin, "shop", 2);
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let waiting = (wait_for_the_sign_in(&mut driver, 3).await, begun(&driver));
        the_sign_in_fails(&mut driver, first).await;
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 0)).await;
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (1, 0)).await;
        let counted = held_back(&driver, crate::driver::THE_SOCKETS_SIGN_IN);
        // After the first wait: the second.
        let second = a_moment_then_the_head(&mut driver, &plugin, 2000, 3);
        // (The node holds that one too: it is answered, so that nothing
        // of the test's is left waiting at its end.)
        if second == 2 {
            let last = the_read_held_back(&mut driver, &mut played).await;
            the_sign_in_fails(&mut driver, last).await;
        }
        let ended = vec![Err(NOT_TAKEN.to_string())];
        assert_eq!(
            (waiting, shops, banks, counted, second, hellos(&node)),
            ((3, 1), ended.clone(), ended, Some(1), 2, named(&[OLD]))
        );
    }

    /// THE NAME THE SOCKET'S RECORD IS KEPT UNDER IS ONE NO APP CAN HAVE
    /// (`psibase_broker::valid_app`): an app's own record is kept under
    /// the app's name. THE FAULT: a name an app can have.
    #[test]
    fn the_sockets_record_is_kept_under_a_name_no_app_can_have() {
        assert!(!psibase_broker::valid_app(
            crate::driver::THE_SOCKETS_SIGN_IN
        ));
    }

    /// A RENEWAL ON ANOTHER NETWORK LEAVES THE HOME'S SESSION FILE AS IT
    /// WAS. The home's session file says alice, with her key `alice`,
    /// signed in on one network (a node's address and a chain's id) by
    /// the sign-in 4, with a token of that network. A driver of that home
    /// acts for alice with a key of the same name ON ANOTHER NETWORK
    /// (another address, another chain's id), holds a token of its own
    /// there, and noted no session, as a command's run notes none. Its
    /// node, at a unix socket, no longer takes that token: a read is
    /// refused, the driver signs in there once, and the read is answered
    /// with the token that sign-in was given, which the driver holds. THE
    /// HOME'S FILE says what it said: its network, its account, its key,
    /// its number AND ITS TOKEN. THE FAULT: a sign-in taken for the home's
    /// own by the account's and the key's names alone, so that the token
    /// one network gave is written to the home's file under the address
    /// and the chain of another.
    #[tokio::test]
    async fn a_renewal_on_another_network_leaves_the_homes_session_file_as_it_was() {
        let dir = format!("/tmp/psicl-ns-{}-side-renews", std::process::id());
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::remove_dir_all(&dir);
        let (mut driver, plugin, home) = a_driver_at(dir, false, "alice", "shop");
        alice_can_sign(&mut driver, &home);
        let record = the_users_record(&driver);
        let socket = home.0.join("node");
        let takes = Takes::of(&[GIVEN]);
        let (mut node, played) =
            such_a_node(Some(socket.as_path()), record, SignIn::Gives, takes).await;
        node.token = driver.node.token.clone();
        node.token.set(Some(OLD.to_string()));
        driver.node = node;
        // The home's own session is on another network.
        let homes = Session {
            api: Some("https://home.localhost/".to_string()),
            chain: Some("decaf".to_string()),
            user: Some("alice".to_string()),
            token: Some("the-homes-own".to_string()),
            key: Some("alice".to_string()),
            sign_in: Some(4),
            ..Session::default()
        };
        homes.save(&Home(home.0.clone())).unwrap();
        reads(&mut driver, &plugin, 1, "query");
        let answer = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        let file = Session::load(&Home(home.0.clone()));
        assert_eq!(
            (
                answer,
                count(&played.lines, LOGIN_LINE),
                driver.node.token.get(),
                (file.api, file.chain, file.user, file.key, file.sign_in),
                file.token
            ),
            (
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                1,
                Some("alices-renewed-1".to_string()),
                (homes.api, homes.chain, homes.user, homes.key, homes.sign_in),
                homes.token
            )
        );
    }

    /// The address of the network whose node a test plays at a unix
    /// socket: that node is reached as `http://psibase.localhost/`
    /// ([`node_at_a_unix_socket`]).
    const AT_THE_SOCKET: &str = "psibase.localhost";

    /// What a session's file says: which sign-in, and with which token.
    type InAFile = (WhichSignIn, Option<String>);

    fn said_by(session: &Session) -> InAFile {
        (session.which_sign_in(), session.token.clone())
    }

    /// What the home's own session file says now.
    fn the_homes_file(home: &OwnHome) -> InAFile {
        said_by(&Session::load(&Home(home.0.clone())))
    }

    /// What the file of the network at `address` beside the home's own
    /// says now, read as it is written (an address with no port: the
    /// file's name is the address). None: the file is not there.
    fn the_file_beside(home: &OwnHome, address: &str) -> Option<InAFile> {
        let path = home.0.join("networks").join(format!("{address}.json"));
        let written: Session = serde_json::from_slice(&std::fs::read(path).ok()?).unwrap();
        Some(said_by(&written))
    }

    /// A session's record as these tests write one: alice, with her key
    /// `alice`, on the network `chain` at `api` (reached by `proxy`), by
    /// the sign-in `number`, with `token`.
    fn alices(api: &str, proxy: Option<String>, chain: &str, number: u64, token: &str) -> Session {
        Session {
            api: Some(api.to_string()),
            proxy,
            chain: Some(chain.to_string()),
            user: Some("alice".to_string()),
            token: Some(token.to_string()),
            key: Some("alice".to_string()),
            sign_in: Some(number),
            ..Session::default()
        }
    }

    /// A home of the test's own in a short folder (a socket's path has a
    /// small bound), removed with it; and how a node at the unix socket
    /// in it is reached.
    fn a_short_home(name: &str) -> (OwnHome, String) {
        let dir = format!("/tmp/psicl-ns-{}-{name}", std::process::id());
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let proxy = format!("unix:{}", dir.join("node").display());
        (OwnHome(dir), proxy)
    }

    /// THE DRIVER OF ALICE'S SESSION AT `place` OF THE HOME, MADE AS A
    /// SEND'S SIDE IS ([`crate::across::Side::session`]), from what that
    /// place's file says: its node's client, its holder with the file's
    /// token, and, for a place beside the home's own, that it is one.
    /// With shop's plugin; alice's key `alice` is in a vault of the test's
    /// own, open. THE NODE LISTENS AT THE UNIX SOCKET IN THE HOME
    /// ([`such_a_node`]): it takes the tokens it gives at a sign-in, and
    /// no other.
    async fn a_session_made_as_a_side(
        home: &OwnHome,
        place: &crate::networks::Place,
        sign_in: SignIn,
    ) -> (Driver, Fake, Played) {
        let mut driver = crate::across::Side::session(&a_runs_setup(home), place, false, false)
            .await
            .unwrap();
        let plugin = Fake::default();
        assert!(driver.broker.add_plugin("shop", Box::new(plugin.clone())));
        driver.settle();
        alice_can_sign(&mut driver, home);
        let record = the_users_record(&driver);
        let socket = home.0.join("node");
        let takes = Takes::of(&[GIVEN]);
        let (_a_client_of_its_own, played) =
            such_a_node(Some(socket.as_path()), record, sign_in, takes).await;
        (driver, plugin, played)
    }

    /// ALICE'S SESSION BESIDE THE HOME'S OWN, on a node that no longer
    /// takes its token. The home's own session file says alice, with her
    /// key `alice`, by the sign-in 4, with a token of its own; THE FILE
    /// BESIDE IT says alice with a key of the same name ON THE SAME
    /// NETWORK'S ID, at another address (the test's node), by the sign-in
    /// 2, with the token [`OLD`]. The driver is made from that file, as a
    /// send's side is ([`a_session_made_as_a_side`]). With it: what the
    /// two files say, the home's own first.
    async fn a_session_beside_the_homes(
        name: &str,
        sign_in: SignIn,
    ) -> (Driver, Fake, OwnHome, Played, (InAFile, InAFile)) {
        let (home, place, said) = the_homes_session_and_one_beside(name, Some(OLD));
        let (driver, plugin, played) = a_session_made_as_a_side(&home, &place, sign_in).await;
        (driver, plugin, home, played, said)
    }

    /// What a run of its own makes its sides with
    /// ([`crate::across::Setup`]): the home, and no holder of a living
    /// session's.
    fn a_runs_setup(home: &OwnHome) -> crate::across::Setup {
        crate::across::Setup {
            home: Home(home.0.clone()),
            dev: HashMap::new(),
            local: false,
            own: None,
        }
    }

    /// A HOME WITH ALICE'S OWN SESSION AND ONE BESIDE IT, as
    /// [`a_session_beside_the_homes`] says the two files: the home's own,
    /// by the sign-in 4, with a token of its own; the file beside it for
    /// the test's node, by the sign-in 2, WITH `token` (none: the file
    /// says no token). With it: that place, as the home says it now, and
    /// what the two files say, the home's own first.
    fn the_homes_session_and_one_beside(
        name: &str,
        token: Option<&str>,
    ) -> (OwnHome, crate::networks::Place, (InAFile, InAFile)) {
        let (home, proxy) = a_short_home(name);
        let dir = Home(home.0.clone());
        let homes = alices(
            "http://psibase.localhost:1/",
            None,
            "c0ffee",
            4,
            "the-homes-own",
        );
        homes.save(&dir).unwrap();
        let mut beside = alices("http://psibase.localhost/", Some(proxy), "c0ffee", 2, OLD);
        beside.token = token.map(str::to_string);
        crate::networks::save_side(&dir, AT_THE_SOCKET, &beside).unwrap();
        let place =
            crate::networks::on(&dir, AT_THE_SOCKET).expect("a session beside the home's own");
        (home, place, (said_by(&homes), said_by(&beside)))
    }

    /// A RENEWAL OF A SESSION BESIDE THE HOME'S OWN IS WRITTEN TO THAT
    /// NETWORK'S FILE, AND TO NO OTHER. The home's own file names the same
    /// network's id, the same account and a key of the same name
    /// ([`a_session_beside_the_homes`]). A read of the session beside it
    /// is refused, its driver signs in once, and the read is answered
    /// with the token that sign-in was given. THE FILE BESIDE THE HOME'S
    /// holds that token, under the sign-in it named; THE HOME'S OWN FILE
    /// says what it said, its token too. THE FAULTS: a driver not told
    /// that its session is one beside the home's (the token is written to
    /// the home's file); the home's file written, or read, whatever the
    /// session; nothing written.
    #[tokio::test]
    async fn a_renewal_beside_the_homes_session_is_written_to_its_own_networks_file_alone() {
        let (mut driver, plugin, home, played, (homes, beside)) =
            a_session_beside_the_homes("beside", SignIn::Gives).await;
        reads(&mut driver, &plugin, 1, "query");
        let answer = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        let renewed = Some("alices-renewed-1".to_string());
        assert_eq!(
            (
                answer,
                count(&played.lines, LOGIN_LINE),
                driver.node.token.get(),
                the_homes_file(&home),
                the_file_beside(&home, AT_THE_SOCKET)
            ),
            (
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                1,
                renewed.clone(),
                homes,
                Some((beside.0, renewed))
            )
        );
    }

    /// THE HOME'S OWN SESSION'S RENEWAL IS WRITTEN TO THE HOME'S FILE, AND
    /// LEAVES THE FILE OF A NETWORK BESIDE IT AS IT WAS. The home's own
    /// file says alice, with her key `alice`, by the sign-in 4, on the
    /// test's node; beside it a file says alice with a key of the same
    /// name on another network, with a token of its own. The driver is
    /// made from the home's own place, as a send's side on the home's own
    /// network is ([`a_session_made_as_a_side`]). A read is refused, the
    /// driver signs in once, and the read is answered. THE HOME'S FILE
    /// holds the token that sign-in was given, under the number it had;
    /// THE FILE BESIDE IT says what it said, its token too. THE FAULTS: a
    /// session said to be one beside the home's whatever its place
    /// (nothing is written); the token written to every file of the home
    /// that names the account and the key; nothing written.
    #[tokio::test]
    async fn the_homes_own_renewal_leaves_the_file_of_a_network_beside_it_as_it_was() {
        let (home, proxy) = a_short_home("homes-own");
        let dir = Home(home.0.clone());
        let homes = alices("http://psibase.localhost/", Some(proxy), "c0ffee", 4, OLD);
        homes.save(&dir).unwrap();
        let other = "beside.localhost";
        let beside = alices(
            "https://beside.localhost/",
            None,
            "decaf",
            2,
            "another-networks",
        );
        crate::networks::save_side(&dir, other, &beside).unwrap();
        let place = crate::networks::on(&dir, AT_THE_SOCKET).expect("the home's own session");
        let (mut driver, plugin, played) =
            a_session_made_as_a_side(&home, &place, SignIn::Gives).await;
        reads(&mut driver, &plugin, 1, "query");
        let answer = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        let renewed = Some("alices-renewed-1".to_string());
        assert_eq!(
            (
                place.home,
                answer,
                count(&played.lines, LOGIN_LINE),
                driver.node.token.get(),
                the_homes_file(&home),
                the_file_beside(&home, other)
            ),
            (
                true,
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                1,
                renewed.clone(),
                (homes.which_sign_in(), renewed),
                Some(said_by(&beside))
            )
        );
    }

    /// WHERE THE FILE BESIDE THE HOME'S OWN IS GONE WHEN THE TOKEN WOULD BE
    /// KEPT, NOTHING IS WRITTEN ANYWHERE. A read of the session beside
    /// the home's own ([`a_session_beside_the_homes`]) is refused, and the
    /// sign-in made for it is with the node, unanswered, when that
    /// network's file is removed. Then the node gives the token: the read
    /// is answered with it and the driver holds it. NO FILE BESIDE THE
    /// HOME'S IS THERE, and THE HOME'S OWN FILE says what it said, its
    /// token too. THE FAULTS: the home's file taken where the other is not
    /// there; the home's file read whatever the session (the file beside
    /// it is made anew); a driver not told that its session is one beside
    /// the home's.
    #[tokio::test]
    async fn a_renewal_beside_whose_file_is_gone_by_then_is_written_nowhere() {
        let (mut driver, plugin, home, mut played, (homes, _)) =
            a_session_beside_the_homes("beside-gone", SignIn::Held).await;
        reads(&mut driver, &plugin, 1, "query");
        let sign_in = the_read_held_back(&mut driver, &mut played).await;
        let removed = crate::networks::remove_side(&Home(home.0.clone()), AT_THE_SOCKET).is_some();
        the_sign_in_is_given(sign_in).await;
        let answer = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        assert_eq!(
            (
                removed,
                answer,
                count(&played.lines, LOGIN_LINE),
                driver.node.token.get(),
                the_homes_file(&home),
                the_file_beside(&home, AT_THE_SOCKET)
            ),
            (
                true,
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                1,
                Some("alices-renewed-1".to_string()),
                homes,
                None
            )
        );
    }

    /// WHERE THE FILE BESIDE THE HOME'S OWN SAYS ANOTHER SIGN-IN WHEN THE
    /// TOKEN WOULD BE KEPT, NOTHING IS WRITTEN ANYWHERE. As
    /// [`a_renewal_beside_whose_file_is_gone_by_then_is_written_nowhere`],
    /// but while the sign-in is with the node that network's file comes
    /// to say a later sign-in of alice's there: the next number, with a
    /// token of its own. Then the node gives the token: the read is
    /// answered with it and the driver holds it. THE FILE BESIDE THE
    /// HOME'S says that later sign-in, with ITS token, and THE HOME'S OWN
    /// FILE says what it said. THE FAULTS: the token written whatever the
    /// file says by then; the home's file read whatever the session; a
    /// driver not told that its session is one beside the home's.
    #[tokio::test]
    async fn a_renewal_beside_whose_file_says_another_sign_in_by_then_is_written_nowhere() {
        let (mut driver, plugin, home, mut played, (homes, _)) =
            a_session_beside_the_homes("beside-later", SignIn::Held).await;
        reads(&mut driver, &plugin, 1, "query");
        let sign_in = the_read_held_back(&mut driver, &mut played).await;
        let later = alices(
            "http://psibase.localhost/",
            None,
            "c0ffee",
            3,
            "a-later-sign-ins",
        );
        crate::networks::save_side(&Home(home.0.clone()), AT_THE_SOCKET, &later).unwrap();
        the_sign_in_is_given(sign_in).await;
        let answer = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        assert_eq!(
            (
                answer,
                count(&played.lines, LOGIN_LINE),
                driver.node.token.get(),
                the_homes_file(&home),
                the_file_beside(&home, AT_THE_SOCKET)
            ),
            (
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                1,
                Some("alices-renewed-1".to_string()),
                homes,
                Some(said_by(&later))
            )
        );
    }

    // ---------------------------------------------------------------
    // A session beside the home's own begins with the token its file
    // says ([`crate::across::Side::session`])

    /// A UNIX SOCKET THAT COUNTS WHAT REACHES IT AND ANSWERS NOTHING: a
    /// listener there, on a thread of its own, which counts each
    /// connection and ends it unanswered. (One is counted before it is
    /// ended, so one that came back to its asker was counted.) PLAYED AS
    /// THE HOME'S VAULT PROCESS ([`ASocketThatCounts::of_the_homes_vault`]),
    /// whatever asks the home's vault with the client a driver is made
    /// with ([`VaultClient::new`]) reaches it: a signature among it.
    /// PLAYED AS A NODE ([`ASocketThatCounts::at`], at the socket a
    /// session's file names as its proxy), every request for that network
    /// does.
    struct ASocketThatCounts {
        asked: std::sync::Arc<AtomicUsize>,
        over: std::sync::Arc<std::sync::atomic::AtomicBool>,
        at: std::path::PathBuf,
        listens: Option<std::thread::JoinHandle<()>>,
    }

    impl ASocketThatCounts {
        /// At the socket the vault of `home` is asked at (`vault.sock` in
        /// the home: `vaultd.rs`).
        fn of_the_homes_vault(home: &OwnHome) -> ASocketThatCounts {
            ASocketThatCounts::at(home.0.join("vault.sock"))
        }

        fn at(at: std::path::PathBuf) -> ASocketThatCounts {
            let listener = std::os::unix::net::UnixListener::bind(&at).unwrap();
            let asked = std::sync::Arc::new(AtomicUsize::new(0));
            let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (counts, ends) = (asked.clone(), over.clone());
            let listens = std::thread::spawn(move || {
                for ask in listener.incoming() {
                    if ends.load(Ordering::SeqCst) {
                        return;
                    }
                    counts.fetch_add(1, Ordering::SeqCst);
                    drop(ask);
                }
            });
            ASocketThatCounts {
                asked,
                over,
                at,
                listens: Some(listens),
            }
        }

        /// How many connections reached the socket so far.
        fn asked(&self) -> usize {
            self.asked.load(Ordering::SeqCst)
        }
    }

    impl Drop for ASocketThatCounts {
        /// The listener's thread ends with the test: it is told, and woken
        /// by one connection more, which it does not count.
        fn drop(&mut self) {
            self.over.store(true, Ordering::SeqCst);
            let _ = std::os::unix::net::UnixStream::connect(&self.at);
            if let Some(listens) = self.listens.take() {
                let _ = listens.join();
            }
        }
    }

    /// ALICE'S KEY `alice` IN A VAULT OF THE TEST'S OWN on the home, open:
    /// what a side's driver of these tests signs with, once the test has
    /// given it this vault ([`a_side_at`]). It is asked in the test's own
    /// thread, and never at the home's vault socket.
    fn alices_vault(home: &OwnHome) -> VaultClient {
        let vault = VaultClient::of_a_test(&Home(home.0.clone()));
        vault.generate("alice", "a passphrase").unwrap();
        vault.lock_now().unwrap();
        vault.unlock_vault("a test's own password").unwrap();
        vault.unlock("alice", "a passphrase").unwrap();
        assert!(vault.is_unlocked("alice"));
        vault
    }

    /// THE NODE AT THE UNIX SOCKET IN THE HOME, ON A THREAD OF ITS OWN
    /// (as [`a_node_apart`], binding no port): it is there before a side
    /// is made, and it answers while a driver's own thread waits (for an
    /// app's file, and for the sign-in such a file comes to). A signer is
    /// given the record of alice's key in `vault`. Otherwise
    /// [`such_a_node`].
    fn the_node_in(
        home: &OwnHome,
        vault: &VaultClient,
        sign_in: SignIn,
        takes: &Takes,
    ) -> (Played, Apart) {
        let key = vault.public_key("alice").unwrap();
        let record = crate::checker::tests::record_holding(&key, "code A");
        let (at, takes) = (home.0.join("node"), takes.clone());
        let (made, comes) = std::sync::mpsc::channel();
        let (apart, ended) = tokio::sync::oneshot::channel::<()>();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let (_a_client_of_its_own, played) =
                    such_a_node(Some(at.as_path()), record, sign_in, takes).await;
                let _ = made.send(played);
                let _ = ended.await;
            })
        });
        (comes.recv().unwrap(), apart)
    }

    /// THE DRIVER OF ALICE'S SESSION AT `place`, MADE AS A SIDE IS
    /// ([`crate::across::Side::session`]), from what that place's file
    /// says when it is made. With shop's plugin; and FROM THEN ON with
    /// `vault` as its vault ([`alices_vault`]): whatever is signed while
    /// the side is made is asked of the home's vault.
    async fn a_side_at(
        home: &OwnHome,
        place: &crate::networks::Place,
        vault: &VaultClient,
    ) -> (Driver, Fake) {
        let mut driver = crate::across::Side::session(&a_runs_setup(home), place, false, false)
            .await
            .unwrap();
        let plugin = Fake::default();
        assert!(driver.broker.add_plugin("shop", Box::new(plugin.clone())));
        driver.settle();
        driver.vault = vault.clone();
        (driver, plugin)
    }

    /// Every request line the node got, in the order they came.
    fn asked_of(played: &Played) -> Vec<String> {
        played.lines.lock().unwrap().clone()
    }

    /// A SIDE WHOSE KEPT TOKEN THE NODE TAKES SIGNS NOTHING. The file
    /// beside the home's own says alice's session there, with a token the
    /// node takes. The side is made and shop's plugin reads: answered at
    /// once. THE NODE WAS ASKED FOR THAT READ AND NOTHING ELSE (how shop
    /// takes a query, [`DOOR_LINE`], and the read), AND NOTHING REACHED
    /// THE HOME'S VAULT ([`ASocketThatCounts`]; an ask of the test's own,
    /// made after, does). The side holds the token it began
    /// with, and both files say what they said. THE FAULTS: a sign-in
    /// made for a side before it is opened, whatever its token (the node
    /// is asked for the head and the account's record, and the vault to
    /// sign); a side begun with no token (its read is told
    /// `not-signed-in`).
    #[tokio::test]
    async fn a_side_whose_kept_token_the_node_takes_signs_nothing() {
        let (home, place, said) = the_homes_session_and_one_beside("side-taken", Some(OLD));
        let counts = ASocketThatCounts::of_the_homes_vault(&home);
        let vault = alices_vault(&home);
        let (played, _apart) = the_node_in(&home, &vault, SignIn::Gives, &Takes::of(&[OLD]));
        let (mut driver, plugin) = a_side_at(&home, &place, &vault).await;
        reads(&mut driver, &plugin, 1, "query");
        let answer = answered_within(&mut driver, &plugin, 1, &played.lines, (0, 1)).await;
        let signed = counts.asked();
        let _ = VaultClient::new(&Home(home.0.clone())).is_unlocked("alice");
        assert_eq!(
            (
                answer,
                asked_of(&played),
                (signed, counts.asked()),
                driver.node.token.get(),
                the_homes_file(&home),
                the_file_beside(&home, AT_THE_SOCKET)
            ),
            (
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                vec![DOOR_LINE.to_string(), READ_LINE.to_string()],
                (0, 1),
                Some(OLD.to_string()),
                said.0,
                Some(said.1)
            )
        );
    }

    /// A SIDE WHOSE KEPT TOKEN THE NODE REFUSES SIGNS IN ONCE, AND THE
    /// NEXT SIDE SIGNS NOTHING. The file beside the home's own says
    /// alice's session there, with a token the node no longer takes. The
    /// side is made and shop's plugin reads: the read is refused, the
    /// side's driver signs in ONCE (one asking for the account's record,
    /// and nothing of the sign-in carries a token), and the read, sent
    /// once more, is answered. THAT NETWORK'S FILE HOLDS THE NEW TOKEN,
    /// under the sign-in it named. THE NEXT SIDE, made from what that file
    /// says then, reads and is answered at once: nothing is signed for
    /// it. Three reads in all: with the kept token, and twice with the
    /// given one. The home's own file says what it said. THE FAULTS: the
    /// token not written (the next side begins with the old one and signs
    /// again); a sign-in made for a side before it is opened (the
    /// account's record is asked for more than once); a side begun with
    /// no token (its read is told `not-signed-in`).
    #[tokio::test]
    async fn a_side_whose_kept_token_the_node_refuses_signs_in_once_and_the_next_side_signs_nothing(
    ) {
        let (home, place, said) = the_homes_session_and_one_beside("side-refused", Some(OLD));
        let vault = alices_vault(&home);
        let (played, _apart) = the_node_in(&home, &vault, SignIn::Gives, &Takes::of(&[GIVEN]));
        let (mut driver, plugin) = a_side_at(&home, &place, &vault).await;
        reads(&mut driver, &plugin, 1, "query");
        let first = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        let kept = the_file_beside(&home, AT_THE_SOCKET);
        let next = crate::networks::on(&Home(home.0.clone()), AT_THE_SOCKET)
            .expect("the session beside the home's own");
        let (mut second, its_plugin) = a_side_at(&home, &next, &vault).await;
        reads(&mut second, &its_plugin, 1, "query");
        let then = answered_within(&mut second, &its_plugin, 1, &played.lines, (1, 3)).await;
        let answered = Ok(psio::to_pssz(&ANSWER.to_vec()));
        assert_eq!(
            (
                first,
                kept,
                then,
                sign_ins(&played),
                what_sign_ins_asked(&played),
                the_tokens_reads_went_with(&played),
                the_homes_file(&home)
            ),
            (
                answered.clone(),
                Some((said.1 .0, Some(FIRST_GIVEN.to_string()))),
                answered,
                1,
                (1, vec![]),
                went_with(&[OLD, FIRST_GIVEN, FIRST_GIVEN]),
                said.0
            )
        );
    }

    /// THE SAME WHERE THE REFUSED REQUEST IS THE FIRST A SIDE MAKES: THE
    /// ONE FOR THE BRIDGE'S PLUGIN. The node refuses that file for the
    /// kept token. The side's driver signs in ONCE and asks for the file
    /// once more, with the token it was given (the node of these tests
    /// has no such file: its 404 is what the asker is told, and that is
    /// not the sign-in's). The side holds the new token and that
    /// network's file has it, under the sign-in it named; the home's own
    /// file says what it said. THE FAULTS: the token not written; a side
    /// begun with no token (the file is asked for once, and nothing is
    /// signed).
    #[tokio::test]
    async fn a_side_whose_plugin_file_is_refused_for_the_kept_token_signs_in_once_and_asks_once_more(
    ) {
        let (home, place, said) = the_homes_session_and_one_beside("side-file", Some(OLD));
        let vault = alices_vault(&home);
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_plugin_files_go(&[Then::Refused]);
        let (played, _apart) = the_node_in(&home, &vault, SignIn::Gives, &takes);
        let (mut driver, _plugin) = a_side_at(&home, &place, &vault).await;
        let why = match driver.plugin(crate::across::BRIDGE) {
            Ok(_) => "it was fetched".to_string(),
            Err(error) => format!("{error:#}"),
        };
        let renewed = Some(FIRST_GIVEN.to_string());
        assert_eq!(
            (
                why.as_str(),
                the_tokens_files_were_asked_with(&played),
                sign_ins(&played),
                driver.node.token.get(),
                the_file_beside(&home, AT_THE_SOCKET),
                the_homes_file(&home)
            ),
            (
                "bridge has no client plugin: bridge/client/client-plugin.wasm: 404 Not Found",
                went_with(&[OLD, FIRST_GIVEN]),
                1,
                renewed.clone(),
                Some((said.1 .0, renewed)),
                said.0
            )
        );
    }

    /// A SESSION WHOSE FILE SAYS NO TOKEN IS SIGNED FOR BY NOTHING. The
    /// file beside the home's own says alice, her key and the sign-in 2,
    /// AND NO TOKEN (no command of psicl's writes such a file). The side
    /// is made and shop's plugin reads: the read goes with no token, the
    /// node answers 401, and the plugin is told that the network no
    /// longer takes the sign-in. NOTHING WAS SIGNED: the node was asked
    /// for that read alone (how shop takes a query, and the read),
    /// nothing reached the home's vault, the side holds no token, and the
    /// file says what it said. THE FAULT: a sign-in
    /// made for a side before it is opened (it signs for a file with no
    /// token too).
    #[tokio::test]
    async fn a_side_whose_file_says_no_token_is_signed_for_by_nothing() {
        let (home, place, said) = the_homes_session_and_one_beside("side-no-token", None);
        let counts = ASocketThatCounts::of_the_homes_vault(&home);
        let vault = alices_vault(&home);
        let (played, _apart) = the_node_in(&home, &vault, SignIn::Gives, &Takes::of(&[GIVEN]));
        let (mut driver, plugin) = a_side_at(&home, &place, &vault).await;
        reads(&mut driver, &plugin, 1, "query");
        let told = answered_within(&mut driver, &plugin, 1, &played.lines, (0, 1)).await;
        assert_eq!(
            (
                told,
                asked_of(&played),
                the_tokens_reads_went_with(&played),
                counts.asked(),
                driver.node.token.get(),
                the_file_beside(&home, AT_THE_SOCKET)
            ),
            (
                Err(NOT_TAKEN.to_string()),
                vec![DOOR_LINE.to_string(), READ_LINE.to_string()],
                vec![None],
                0,
                None,
                Some(said.1)
            )
        );
    }

    // ---------------------------------------------------------------
    // The record of a network's carries, in the living session's driver
    // ([`Driver::carry_ended`], [`Driver::carry_waits`]), and what a side
    // on the other network says of its sign-ins ([`last_sign_in`])

    /// The bridge's view on terminal 1 asks the client to carry a
    /// transfer to `network` (the view's request `number`).
    fn the_bridges_view_carries(driver: &mut Driver, view: &Fake, number: u64, network: &str) {
        view.will_say(psibase_client_plugin::envelope::Envelope {
            instance: view.instance(),
            request: number,
            to: psibase_client_plugin::envelope::HOST.to_string(),
            method: "carry".to_string(),
            body: psio::to_pssz(&(network.to_string(), 7u64, "Qk9EWQ".to_string())),
            ..Default::default()
        });
        driver.tell_view(1, crate::across::BRIDGE, "poke", vec![]);
        driver.settle();
    }

    /// What the view's request `number` was answered, as a carry is
    /// answered: whether the transfer arrived, and the line. None: it has
    /// no answer, or was refused.
    fn the_carrys_answer(view: &Fake, number: u64) -> Option<(bool, String)> {
        let (how, said) = view.replies(number).pop()?;
        match how == ERROR {
            true => None,
            false => psio::from_pssz::<(bool, String)>(&said).ok(),
        }
    }

    /// A CARRY TO `network` IS OVER IN `living`'S LOOP, with `sign_in` as
    /// how the sign-ins stand that it made there: what a carry's thread
    /// says last ([`crate::across::Event::Done`]). (What it answers is a
    /// request no view made.)
    fn a_carry_is_over(living: &mut Driver, network: &str, sign_in: LastSignIn) {
        let over = crate::across::Event::Done {
            reply: crate::across::Reply::Outside {
                seat: 1,
                app: crate::across::BRIDGE.to_string(),
                local: 99,
            },
            carried: psibase_client_plugin::term::Carried {
                arrived: false,
                text: String::new(),
            },
            network: network.to_string(),
            sign_in,
        };
        crate::across::event(living, over);
    }

    /// A CARRY TO A NETWORK WHOSE RECORD STANDS IS ANSWERED AT ONCE, AND
    /// NEITHER NETWORK IS ASKED ANYTHING. Alice is signed in on the home's
    /// network and on one beside it. A carry to that one ended with a
    /// sign-in that came to nothing. The bridge's view asks for the next:
    /// answered in that turn, that it did not arrive, with the sentence.
    /// NOTHING REACHED THE NODE OF EITHER NETWORK, AND NOTHING THE HOME'S
    /// VAULT ([`ASocketThatCounts`], at each of the three sockets). THE
    /// FAULT: the record not read where a carry is asked for (the view
    /// has no answer in that turn; a carry is begun, which is waited for
    /// here until it is over, and the home's node was asked for the
    /// bridge's plugin). OF THE THREE COUNTS ONLY THE HOME'S NODE'S CAN BE
    /// OTHER THAN 0 HERE: such a carry ends at the home's side, whose
    /// socket answers nothing, before the other node or the vault is
    /// asked. The two other counts say that nothing reached those
    /// sockets, and no fault of this case turns them.
    #[tokio::test]
    async fn a_carry_under_its_networks_record_is_answered_at_once_and_asks_neither_network() {
        let (home, _there, _said) = the_homes_session_and_one_beside("carry-waits", Some(OLD));
        let (mut driver, _plugin, _the_same_home) =
            a_driver_at(home.0.clone(), true, "alice", "shop");
        driver.apps.node.proxy = Some(format!("unix:{}", home.0.join("here").display()));
        let here = ASocketThatCounts::at(home.0.join("here"));
        let there = ASocketThatCounts::at(home.0.join("node"));
        let vault = ASocketThatCounts::of_the_homes_vault(&home);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let bridge = Fake::default();
        driver.open_view(1, crate::across::BRIDGE, Box::new(bridge.clone()));
        driver.settle();
        a_carry_is_over(&mut driver, AT_THE_SOCKET, LastSignIn::CameToNothing);
        the_bridges_view_carries(&mut driver, &bridge, 7, AT_THE_SOCKET);
        let in_that_turn = the_carrys_answer(&bridge, 7);
        // (No answer in that turn: a carry was begun. Until it is over,
        // so that what it asked is counted.)
        let end = Instant::now() + Duration::from_secs(60);
        while bridge.replies(7).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let waits =
            "This terminal has not been able to sign in on psibase.localhost, so it waits there.";
        assert_eq!(
            (in_that_turn, here.asked(), there.asked(), vault.asked()),
            (Some((false, waits.to_string())), 0, 0, 0)
        );
    }

    /// THE RECORD IS ONE NETWORK'S, AND IT IS LIFTED BY A MOMENT OF THE
    /// BRIDGE'S VIEW, NOT SOONER THAN THE WAIT, AND BY NO OTHER VIEW'S. A
    /// carry's sign-in came to nothing: a carry to that network waits. A
    /// CARRY TO ANOTHER NETWORK DOES NOT WAIT; and one to that other whose
    /// sign-in was made is over: the first network's record stands as it
    /// stood. A key to the bridge's view at once, inside the wait: it
    /// still waits. Two seconds on, by the driver's clock, a key to shop's
    /// view: it still waits. Then a key to the bridge's view: it waits no
    /// more. THE FAULTS: a record kept under one name for every network;
    /// a carry held where any network's record stands; a made sign-in
    /// that ends every network's record; the record passed on whatever
    /// its wait; the record on the list of what any view's moment is one
    /// for; the bridge's moment passing no carry's record on.
    #[test]
    fn a_networks_record_is_lifted_by_the_bridges_view_alone_and_not_before_its_wait() {
        const THERE: &str = "closed.localhost:8843";
        const ANOTHER: &str = "third.localhost:8845";
        let (mut driver, _plugin, _home) = a_driver("carry-lifted", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let (shop, bridge) = (Fake::default(), Fake::default());
        driver.open_view(1, "shop", Box::new(shop.clone()));
        driver.open_view(1, crate::across::BRIDGE, Box::new(bridge.clone()));
        driver.settle();
        a_carry_is_over(&mut driver, THERE, LastSignIn::CameToNothing);
        let counted = driver.carry_waits(THERE);
        let to_another = driver.carry_waits(ANOTHER);
        a_carry_is_over(&mut driver, ANOTHER, LastSignIn::Made);
        let after_anothers_was_made = driver.carry_waits(THERE);
        driver.tell_view(1, crate::across::BRIDGE, "key", vec![]);
        let inside_the_wait = driver.carry_waits(THERE);
        driver.ahead_ms += 2_000;
        driver.tell_view(1, "shop", "key", vec![]);
        let after_shops_key = driver.carry_waits(THERE);
        driver.tell_view(1, crate::across::BRIDGE, "key", vec![]);
        let after_the_bridges = driver.carry_waits(THERE);
        assert_eq!(
            (
                (counted, to_another, after_anothers_was_made),
                (inside_the_wait, after_shops_key, after_the_bridges)
            ),
            ((true, false, true), (true, true, false))
        );
    }

    /// HOW THE SIGN-INS STAND AT A SIDE'S HOLDER after one read of shop's
    /// plugin, on a side begun with the token [`OLD`] ([`a_side_at`]; its
    /// node answers a sign-in as `sign_in` says, and takes the tokens
    /// `takes` names). Asked by a handle taken before the side made a
    /// request, AFTER THE SIDE'S DRIVER IS GONE, as a carry asks
    /// ([`last_sign_in`]).
    async fn a_sides_sign_in(name: &str, sign_in: SignIn, takes: &[&str]) -> LastSignIn {
        let (home, place, _said) = the_homes_session_and_one_beside(name, Some(OLD));
        let vault = alices_vault(&home);
        let (played, _apart) = the_node_in(&home, &vault, sign_in, &Takes::of(takes));
        let (mut driver, plugin) = a_side_at(&home, &place, &vault).await;
        let holder = driver.apps.node.token.clone();
        reads(&mut driver, &plugin, 1, "query");
        let _ = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        drop(driver);
        last_sign_in(&holder)
    }

    /// A CARRY IS COUNTED ONCE, WHICHEVER OF THE THREE WAYS ITS SIGN-IN
    /// CAME TO NOTHING, AND THE RECORD ENDS WITH A CARRY WHOSE SIGN-IN WAS
    /// MADE. Five sides, one after another, each reading once
    /// ([`a_sides_sign_in`]); after each, a carry to one network is over
    /// in the living session's driver with what that side's holder says
    /// ([`a_carry_is_over`]). With each, what the record of that network
    /// counts:
    ///   - the node refuses the side's token, and the sign-in cannot be
    ///     made: it came to nothing; 1;
    ///   - the node refuses the sign-in: it came to nothing; 2;
    ///   - the sign-in is made, and the node refuses the token it gave:
    ///     it came to nothing; 3;
    ///   - the node takes the side's token, and nothing is signed: no
    ///     sign-in to speak of; the record is as it was, 3;
    ///   - the sign-in is made and its token taken: made; THE RECORD IS
    ///     GONE.
    /// THE FAULTS: a sign-in that could not be made not kept at the
    /// holder; a refused one not kept; the stop not looked at (the third
    /// is said to be made, and ends the record); a carry that signed
    /// nothing ending the record; a made sign-in that leaves the record
    /// standing; a carry counted twice.
    #[tokio::test]
    async fn a_carry_is_counted_once_however_its_sign_in_came_to_nothing_and_a_made_one_ends_the_record(
    ) {
        const THERE: &str = "closed.localhost:8843";
        let (mut living, _plugin, _home) = a_driver("carry-counted", false);
        let sides: [(&str, SignIn, &[&str]); 5] = [
            ("c-not-made", SignIn::Fails, &[]),
            ("c-refused", SignIn::Refuses, &[]),
            ("c-no-help", SignIn::Gives, &[]),
            ("c-taken", SignIn::Gives, &[OLD]),
            ("c-made", SignIn::Gives, &[GIVEN]),
        ];
        let mut seen = Vec::new();
        for (name, sign_in, takes) in sides {
            let stands = a_sides_sign_in(name, sign_in, takes).await;
            a_carry_is_over(&mut living, THERE, stands);
            let counted = living
                .failed_subs
                .get(&Driver::carrys_record(THERE))
                .map(|failed| failed.count);
            seen.push((stands, counted));
        }
        assert_eq!(
            seen,
            vec![
                (LastSignIn::CameToNothing, Some(1)),
                (LastSignIn::CameToNothing, Some(2)),
                (LastSignIn::CameToNothing, Some(3)),
                (LastSignIn::None, Some(3)),
                (LastSignIn::Made, None)
            ]
        );
    }

    /// WHOSE SESSION THE SIDE ON THE OTHER NETWORK IS, AND WHAT IS IN THE
    /// WAY OF A SIGN-IN FOR IT, in the rows of
    /// [`where_the_side_there_cannot_be_opened_the_line_goes_by_how_the_open_ended`].
    #[derive(Clone, Copy)]
    enum Whose {
        /// A session beside the home's own, with the token [`OLD`] and
        /// its key open ([`the_homes_session_and_one_beside`]).
        Beside,
        /// THE HOME'S OWN SESSION: the home's session file names the
        /// test's node, with the token [`OLD`], and no file is beside it.
        TheHomesOwn,
        /// A session beside the home's own WHOSE KEY IS LOCKED by the time
        /// its side is opened.
        BesideKeyLocked,
        /// A session beside the home's own WHOSE FILE SAYS NO TOKEN.
        BesideNoToken,
    }

    /// The home of such a row, and the place of the session its side is
    /// of ([`Whose`]), as the home says it.
    fn a_home_with(name: &str, whose: Whose) -> (OwnHome, crate::networks::Place) {
        let token = match whose {
            Whose::TheHomesOwn => {
                let (home, proxy) = a_short_home(name);
                let dir = Home(home.0.clone());
                let homes = alices("http://psibase.localhost/", Some(proxy), "c0ffee", 4, OLD);
                homes.save(&dir).unwrap();
                let place =
                    crate::networks::on(&dir, AT_THE_SOCKET).expect("the home's own session");
                return (home, place);
            }
            Whose::BesideNoToken => None,
            Whose::Beside | Whose::BesideKeyLocked => Some(OLD),
        };
        let (home, place, _files) = the_homes_session_and_one_beside(name, token);
        (home, place)
    }

    /// WHERE THE SIDE ON THE OTHER NETWORK CANNOT BE OPENED, THE LINE GOES
    /// BY HOW THE OPEN ENDED, NOT BY WHOSE HOLDER IT IS
    /// ([`crate::across::begun_there`]). The node of each side has no
    /// plugin of the bridge's, so no side is opened; before it says so it
    /// refuses the plugin for what it is asked with as the test says. A
    /// session beside the home's own, its key open:
    ///   - not at all, and nothing is signed: the network "could not be
    ///     reached";
    ///   - once, and the sign-in is made (the file is asked for once more
    ///     with the new token, and is not there): "could not be reached"
    ///     too;
    ///   - once, and the sign-in cannot be made: "This terminal has not
    ///     been able to sign in on …";
    ///   - once, and the node refuses the sign-in: the same;
    ///   - twice, the second time for the token the sign-in gave: the
    ///     same.
    /// THE SAME SENTENCE WHERE THE OPEN ENDED IN THE SIGN-IN AND NO HOLDER
    /// SAYS THAT ONE CAME TO NOTHING ([`Whose`]), the plugin refused once
    /// in each:
    ///   - THE HOME'S OWN SESSION is the side there (what a send from
    ///     another network to the home's own opens), and the sign-in
    ///     cannot be made: no holder is handed out for that side;
    ///   - the key is locked by the time the side is opened: no sign-in
    ///     is begun, and the holder says none;
    ///   - the session's file says no token, and the node answers the
    ///     request that carried none 401: no sign-in is begun, and the
    ///     holder says none.
    /// With each line, what the holder handed out for that side says
    /// once the side is gone (none: no holder was handed out). THE
    /// FAULTS: either sentence put in the other's place; the sentence
    /// chosen by what the holder says of a sign-in (the last three rows
    /// read "could not be reached").
    #[tokio::test]
    async fn where_the_side_there_cannot_be_opened_the_line_goes_by_how_the_open_ended() {
        const REACHED: &str = "psibase.localhost could not be reached, so it waits there.";
        const SIGNED: &str =
            "This terminal has not been able to sign in on psibase.localhost, so it waits there.";
        // (How often the node refuses the plugin before it says that it
        // has none.)
        let (once, twice): (&[Then], &[Then]) = (&[Then::Refused], &[Then::Refused; 2]);
        let roads: [(&str, Whose, SignIn, &[Then]); 8] = [
            ("o-none", Whose::Beside, SignIn::Gives, &[]),
            ("o-made", Whose::Beside, SignIn::Gives, once),
            ("o-not-made", Whose::Beside, SignIn::Fails, once),
            ("o-refused", Whose::Beside, SignIn::Refuses, once),
            ("o-no-help", Whose::Beside, SignIn::Gives, twice),
            ("o-home", Whose::TheHomesOwn, SignIn::Fails, once),
            ("o-locked", Whose::BesideKeyLocked, SignIn::Gives, once),
            ("o-no-token", Whose::BesideNoToken, SignIn::Gives, once),
        ];
        let mut said = Vec::new();
        for (name, whose, sign_in, files) in roads {
            let (home, place) = a_home_with(name, whose);
            let vault = alices_vault(&home);
            let takes = Takes::of(&[GIVEN]);
            takes.the_next_plugin_files_go(files);
            let (_played, _apart) = the_node_in(&home, &vault, sign_in, &takes);
            let (driver, _plugin) = a_side_at(&home, &place, &vault).await;
            if matches!(whose, Whose::BesideKeyLocked) {
                vault.lock_now().unwrap();
            }
            let mut holder = None;
            let opened =
                crate::across::begun_there(&place, driver, AT_THE_SOCKET, "a link", &mut holder);
            let line = opened.err().map(|finished| finished.text);
            said.push((line, holder.as_ref().map(last_sign_in)));
        }
        let line = |text: &str| Some(text.to_string());
        assert_eq!(
            said,
            vec![
                (line(REACHED), Some(LastSignIn::None)),
                (line(REACHED), Some(LastSignIn::Made)),
                (line(SIGNED), Some(LastSignIn::CameToNothing)),
                (line(SIGNED), Some(LastSignIn::CameToNothing)),
                (line(SIGNED), Some(LastSignIn::CameToNothing)),
                (line(SIGNED), None),
                (line(SIGNED), Some(LastSignIn::None)),
                (line(SIGNED), Some(LastSignIn::None))
            ]
        );
    }

    /// THE MOMENT THAT ENDS THE STOP IS THE ONE THAT PASSES ON. The
    /// renewal's sign-in could not be made: shop's subscription was told,
    /// and its next one is held. Two seconds on, ONE moment in shop's
    /// view: the held subscription is passed on, and a sign-in is begun
    /// for the socket in that moment. THE FAULT: the stop looked at only
    /// after the app's held calls were passed on, so that the one this
    /// moment passed on is told once more that the network no longer
    /// takes the sign-in, and nothing is begun for it.
    #[tokio::test]
    async fn the_moment_that_ends_the_stop_has_what_it_passes_on_go_the_whole_road() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-not-made-passed", false, SignIn::Fails, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 0)).await;
        subscribes(&mut driver, &plugin, "shop", 2);
        let held = (driver.held.len(), begun(&driver));
        driver.ahead_ms += 2000;
        driver.moment("shop");
        let passed = (driver.held.len(), begun(&driver));
        let again = told(&mut driver, &plugin, 2, 1, &played, &node, (2, 0)).await;
        assert_eq!(
            (shops, held, passed, again, count(&played.lines, LOGIN_LINE)),
            (
                vec![Err(NOT_TAKEN.to_string())],
                (1, 1),
                (0, 2),
                vec![Err(NOT_TAKEN.to_string())],
                2
            )
        );
    }

    /// WHERE THERE IS NO SIGN-IN TO RENEW A CLOSED CONNECTION IS TOLD, AND
    /// NOTHING IS SIGNED. The session names no key. The connection, which
    /// named the session's token, is closed 4401: shop's plugin is told
    /// that the network no longer takes the sign-in; no sign-in is made,
    /// though the node would give one; no terminal is led anywhere; the
    /// socket rests. THE FAULT: a plugin left waiting for a subscription
    /// on a socket that will not connect.
    #[tokio::test]
    async fn a_connection_closed_where_the_session_names_no_key_is_told_and_nothing_is_signed() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-no-key", false, SignIn::Gives, &takes).await;
        driver.key = None;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 0)).await;
        assert_eq!(
            (
                shops,
                led_to(&driver),
                count(&played.lines, LOGIN_LINE),
                hellos(&node),
                rests(&driver)
            ),
            (
                vec![Err(NOT_TAKEN.to_string())],
                (false, false, false),
                0,
                named(&[OLD]),
                true
            )
        );
    }

    /// A RENEWAL MADE FOR A READ CONNECTS A SOCKET THAT RESTS. The key is
    /// locked: the connection is closed 4401, nothing is signed and the
    /// socket rests. The key is opened, and a plugin READS: that read is
    /// refused, the host signs in, once, and the read is answered. THE
    /// SESSION HOLDS ANOTHER TOKEN NOW, AND THE SOCKET CONNECTS WITH IT,
    /// with no subscription asked for and no sign-in of its own. THE
    /// FAULT: a socket that stays closed, and a screen that says "not
    /// live", beside a session whose reads are answered.
    #[tokio::test]
    async fn a_renewal_made_for_a_read_connects_a_socket_that_rests() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_session_before_its_socket("h-woken", true, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 0)).await;
        let rested = (shops, rests(&driver), hellos(&node));
        driver.vault.unlock("alice", "a passphrase").unwrap();
        reads(&mut driver, &plugin, 2, "query");
        let read = answered_within(&mut driver, &plugin, 2, &played.lines, (1, 2)).await;
        let live = until(&mut driver, &played, &node, (1, 2), lives).await;
        assert_eq!(
            (
                rested,
                read,
                live,
                hellos(&node),
                count(&played.lines, LOGIN_LINE)
            ),
            (
                (vec![Err(NOT_TAKEN.to_string())], true, named(&[OLD])),
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                true,
                named(&[OLD, "alices-renewed-1"]),
                1
            )
        );
    }

    /// A GUEST'S CLOSED CONNECTION GETS ONE NEW GUEST'S TOKEN. Nobody is
    /// signed in; the session holds a guest's token whose time is over. A
    /// plugin follows the chain's head: the connection names the guest's
    /// token and is closed 4401. ONE new guest's token is asked of the
    /// node, the socket connects with it and lives. THE FAULT: a guest's
    /// socket left closed, though a guest's token is to be had for the
    /// asking.
    #[tokio::test]
    async fn a_guests_closed_connection_gets_one_new_guests_token_and_lives() {
        let takes = Takes::of(&[GUEST_GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_guests_session("g-renewed", SignIn::Gives, &takes).await;
        follows_the_head(&mut driver, &plugin, "shop", 1);
        let moved = until(&mut driver, &played, &node, (1, 2), |driver| {
            lives(driver) || rests(driver)
        })
        .await;
        assert_eq!(
            (
                (moved, lives(&driver)),
                hellos(&node),
                count(&played.lines, GUEST_LINE)
            ),
            ((true, true), named(&[A_GUESTS, "a-guests-renewed-1"]), 1)
        );
    }

    /// A GUEST'S TOKEN THAT COULD NOT BE HAD IS ASKED FOR AGAIN AT THE
    /// NEXT SUBSCRIPTION, AND BY NO CLOCK. The node answers a guest's
    /// sign-in with a failure of its own (503): the socket rests, with one
    /// connection made and one guest's token asked for. A plugin follows
    /// the head once more: a guest's token is asked for once more, and the
    /// socket rests again when that fails too. And the plugin that follows
    /// the head is told of no end: what the host answers by itself is not
    /// over when the socket rests, and no guest is told of a sign-in
    /// through a plugin. THE FAULT: a guest's socket that never tries
    /// again; one that asks by itself for as long as the node fails; every
    /// subscription ended at rest, the host's own among them.
    #[tokio::test]
    async fn a_guests_token_that_could_not_be_had_is_asked_for_at_the_next_subscription() {
        let takes = Takes::of(&[GUEST_GIVEN]);
        let (mut driver, plugin, _home, played, node) =
            a_guests_session("g-not-made", SignIn::Fails, &takes).await;
        follows_the_head(&mut driver, &plugin, "shop", 1);
        let rested = until(&mut driver, &played, &node, (1, 1), rests).await;
        let first = (rested, count(&played.lines, GUEST_LINE));
        follows_the_head(&mut driver, &plugin, "shop", 2);
        let again = until(&mut driver, &played, &node, (2, 1), |driver| {
            count(&played.lines, GUEST_LINE) == 2 && rests(driver)
        })
        .await;
        assert_eq!(
            (
                first,
                again,
                count(&played.lines, GUEST_LINE),
                hellos(&node),
                what_it_was_told(&plugin, 1)
            ),
            (
                (true, 1),
                true,
                2,
                named(&[A_GUESTS]),
                vec![Ok((0, Some(Vec::new()), Vec::new()))]
            )
        );
    }

    /// A GUEST WHOSE NEW TOKEN THE NODE CLOSES THE CONNECTION FOR TOO
    /// RESTS, UNDER A RENEWAL'S BOUND, AND READS A GUEST'S SENTENCE. The
    /// node takes no token. The connection is closed 4401, one new guest's
    /// token is asked for, and the connection made with it is closed 4401
    /// too: the socket rests. Two more subscriptions to the head ask for
    /// NO further guest's token and make no connection. The screen says
    /// that the network is not taking guests now, NEVER that it "no longer
    /// takes this sign-in": a guest has none. Nobody is led anywhere. THE
    /// FAULT: a guest's token asked for at every subscription of a plugin,
    /// on a node that takes none; a guest told of a sign-in, or led to the
    /// sign-in screen, for one nobody made.
    #[tokio::test]
    async fn a_guest_whose_new_token_is_refused_too_rests_and_reads_a_guests_sentence() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, played, node) =
            a_guests_session("g-no-help", SignIn::Gives, &takes).await;
        follows_the_head(&mut driver, &plugin, "shop", 1);
        let rested = until(&mut driver, &played, &node, (1, 2), |driver| {
            rests(driver) && hellos(&node).len() == 2
        })
        .await;
        follows_the_head(&mut driver, &plugin, "shop", 2);
        follows_the_head(&mut driver, &plugin, "shop", 3);
        let still = until(&mut driver, &played, &node, (1, 2), rests).await;
        assert_eq!(
            (
                (rested, still),
                not_live(&driver),
                hellos(&node),
                count(&played.lines, GUEST_LINE),
                led_to(&driver)
            ),
            (
                (true, true),
                Some("not live: the network is not taking guests now"),
                named(&[A_GUESTS, "a-guests-renewed-1"]),
                1,
                (false, false, false)
            )
        );
    }

    /// A GUEST'S REFUSED READ ASKS FOR NO GUEST'S TOKEN: that road is the
    /// connection's alone, whose close 4401 is the node's word on the
    /// token. Nobody is signed in; the session holds a guest's token the
    /// node does not take, and the node would give another for the asking.
    /// A plugin reads: the read goes out once and the plugin is told, as
    /// before. THE FAULT: a new guest's token asked for at a read's 401,
    /// which may be a service's own, and the read sent again with it.
    #[tokio::test]
    async fn a_guests_refused_read_is_told_and_asks_for_no_guests_token() {
        let takes = Takes::of(&[GUEST_GIVEN]);
        let (mut driver, plugin, _home, played, _node) =
            a_guests_session("g-read", SignIn::Gives, &takes).await;
        reads(&mut driver, &plugin, 1, "query");
        let read = answered_within(&mut driver, &plugin, 1, &played.lines, (0, 2)).await;
        assert_eq!(
            (
                read,
                count(&played.lines, GUEST_LINE),
                count(&played.lines, READ_LINE)
            ),
            (Err(NOT_TAKEN.to_string()), 0, 1)
        );
    }

    /// A SECOND DRIVER ON THE FIRST'S HOLDER OF THE TOKEN, as the home's
    /// side of a carry is one beside the home's own (`across.rs`): on the
    /// same home, at the same node, with the same key in the same vault,
    /// AND WITH THE SAME HOLDER, which a process of its own has not. It
    /// notes nothing of the home's file, as a carry's side notes nothing.
    /// With shop's plugin, its own. (What comes last is the same home once
    /// more: the test keeps it to its end.)
    fn a_second_driver(first: &Driver, home: &OwnHome) -> (Driver, Fake, OwnHome) {
        let (mut second, plugin, the_same_home) =
            a_driver_at(home.0.clone(), false, "alice", "shop");
        (second.vault, second.key, second.node) =
            (first.vault.clone(), first.key.clone(), first.node.clone());
        (second, plugin, the_same_home)
    }

    /// OF TWO DRIVERS REFUSED AT ONE MOMENT ONE BEGINS THE SIGN-IN AND THE
    /// OTHER WAITS, by the look at the holder alone ([`Shared::road`]): no
    /// node, and no clock. Both hold the token the node refused, and
    /// nothing is known of any other. Each driver's first look finds that
    /// it comes to a sign-in, and begins none. The first driver's second
    /// look begins it. THE SECOND DRIVER'S SECOND LOOK FINDS THAT ONE IS
    /// BEING MADE, AND WAITS; so does every look after, the first driver's
    /// own among them. The sign-in has its answer (it could not be made):
    /// each driver on the holder is told, once. Then a look that begins
    /// comes to a sign-in again, and the other driver's waits for that
    /// one. THE FAULT: a sign-in begun while one is being made (by the
    /// other driver, or by the same one); a sign-in that is never over; a
    /// driver that is not told. AND EACH SIGN-IN HAS ITS NUMBER: the first
    /// is 1 from the look that finds it is needed, whoever waits for it
    /// waits for 1, its answer is told as 1's, and the next is 2. THE
    /// FAULT: every sign-in numbered alike; a wait that names another
    /// sign-in than the one being made; an answer told under another
    /// number than its sign-in's.
    #[test]
    fn of_two_drivers_refused_at_one_moment_one_begins_and_the_other_waits() {
        use Road::{SignIn, Waits};
        let holder = Held::of(Some(OLD.to_string()));
        let (one, mut ones) = tokio::sync::mpsc::unbounded_channel();
        let (two, mut twos) = tokio::sync::mpsc::unbounded_channel();
        let (which, carried) = (None, Some(OLD.to_string()));
        let look = |driver, begins| {
            let refused = Refused {
                driver,
                which: &which,
                carried: &carried,
                with_the_files: false,
                hello: false,
            };
            holder.renewal(|held, shared| shared.road(held, &refused, begins))
        };
        let first = [look(&one, false), look(&two, false), look(&one, true)];
        let then = [look(&two, true), look(&two, false), look(&one, false)];
        let answer = Renewed::NotMade("the node is stopping".to_string());
        keep_and_tell(&holder, 1, answer);
        let told = [&mut ones, &mut twos].map(|told| {
            let not_made = |msg: Msg| matches!(msg, Msg::Renewed(1, Renewed::NotMade(_)));
            std::iter::from_fn(|| told.try_recv().ok().map(not_made)).collect::<Vec<bool>>()
        });
        let after = [look(&two, true), look(&one, true)];
        assert_eq!(
            (first, then, told, after),
            (
                [SignIn(1), SignIn(1), SignIn(1)],
                [Waits(1), Waits(1), Waits(1)],
                [vec![true], vec![true]],
                [SignIn(2), Waits(2)]
            )
        );
    }

    /// ONE SIGN-IN FOR THE DRIVERS ON ONE HOLDER. Two drivers hold the
    /// session's token in one holder, and the node refuses a read of each
    /// at one moment: the first's sign-in is at the node, unanswered, when
    /// the second's read is refused. THE SECOND WAITS FOR THAT SIGN-IN and
    /// makes none; when the node gives the token, each driver sends its own
    /// read again, once, and each plugin has its answer. One sign-in at
    /// the node, four reads, nobody led anywhere. THE FAULT: a sign-in by
    /// each driver (what was kept per driver: two at the node).
    #[tokio::test]
    async fn two_drivers_on_one_holder_refused_at_one_moment_are_renewed_for_by_one_sign_in() {
        let takes = Takes::of(&[GIVEN]);
        let (mut one, plugin_one, home, mut played) =
            a_session_at_its_node("b-one-sign-in", false, SignIn::Held, &takes, true).await;
        let (mut two, plugin_two, _the_same_home) = a_second_driver(&one, &home);
        reads(&mut one, &plugin_one, 1, "query");
        let sign_in = the_read_held_back(&mut one, &mut played).await;
        reads(&mut two, &plugin_two, 1, "query");
        let waits = a_sign_in_is_under_way(&mut two).await;
        the_sign_in_is_given(sign_in).await;
        let first = answered_within(&mut one, &plugin_one, 1, &played.lines, (1, 4)).await;
        let second = answered_within(&mut two, &plugin_two, 1, &played.lines, (1, 4)).await;
        let answer = psio::to_pssz(&ANSWER.to_vec());
        assert_eq!(
            (
                waits,
                (first, second),
                count(&played.lines, LOGIN_LINE),
                count(&played.lines, READ_LINE),
                (led_to(&one), led_to(&two))
            ),
            (
                true,
                (Ok(answer.clone()), Ok(answer)),
                1,
                4,
                ((false, false, false), (false, false, false))
            )
        );
    }

    /// THE STOP ONE DRIVER SET STOPS THE OTHER, AND EACH LEADS ITS OWN
    /// TERMINALS, ONCE. The node takes no token. The first driver's read
    /// is refused, it signs in, once, and the read sent again with the
    /// token given is refused too: the renewal did not help, its plugin is
    /// told, and ITS terminals are led to the sign-in; the second driver's
    /// are not. Then the second driver's read is refused (it went with
    /// that token, the holder's): it is told at once, NOTHING IS SIGNED FOR
    /// IT, and the second driver's own terminals are led for that same
    /// stop. Its next refused read is told at once too, and its terminal,
    /// which took what it was told, is not led again. One sign-in at the
    /// node, four reads. THE FAULT: a stop kept by the driver that set it
    /// (the second signs in itself: two sign-ins); terminals led by the
    /// driver that set the stop alone; a terminal led at every read.
    #[tokio::test]
    async fn the_stop_one_driver_set_stops_the_other_and_each_leads_its_own_terminals_once() {
        let takes = Takes::of(&[]);
        let (mut one, plugin_one, home, played) =
            a_session_at_its_node("b-stop", false, SignIn::Gives, &takes, true).await;
        let (mut two, plugin_two, _the_same_home) = a_second_driver(&one, &home);
        reads(&mut one, &plugin_one, 1, "query");
        let first = answered_within(&mut one, &plugin_one, 1, &played.lines, (1, 2)).await;
        let led_by_then = (led_to(&one), led_to(&two));
        reads(&mut two, &plugin_two, 1, "query");
        let second = answered_within(&mut two, &plugin_two, 1, &played.lines, (1, 3)).await;
        // (As a terminal's screen takes what it is told: once.)
        let led = std::mem::take(&mut two.terminal(0).sign_in_not_taken);
        reads(&mut two, &plugin_two, 2, "query");
        let third = answered_within(&mut two, &plugin_two, 2, &played.lines, (1, 4)).await;
        let told = Err(NOT_TAKEN.to_string());
        assert_eq!(
            (
                (first, second, third),
                count(&played.lines, LOGIN_LINE),
                count(&played.lines, READ_LINE),
                led_by_then,
                (led, led_to(&two))
            ),
            (
                (told.clone(), told.clone(), told),
                1,
                4,
                ((false, false, true), (false, false, false)),
                (true, (false, false, false))
            )
        );
    }

    /// EACH STOP LEADS ONCE, AND A LATER STOP LEADS AGAIN. A renewal did
    /// not help: the stop, and the terminal is led to the sign-in. Another
    /// terminal of the home renews the sign-in and the node takes its
    /// token: the next refused read is sent again with it and answered,
    /// which lifts the stop, and nobody is led. Then the node takes no
    /// token any more: the next refused read is renewed for by a second
    /// sign-in, which does not help either. A STOP ANEW, AND THE TERMINAL
    /// IS LED AGAIN, though its screen took what it was told the first
    /// time. Two sign-ins in all. THE FAULT: a terminal that was led for
    /// one stop taken as led for every later one.
    #[tokio::test]
    async fn each_stop_leads_once_and_a_later_stop_leads_again() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, home, lines) =
            a_session("b-later-stop", false, SignIn::Gives, &takes, true).await;
        let mut found = Vec::new();
        for (number, most, taken) in [
            (1, (1, 2), None),
            (2, (1, 4), Some("another-terminals")),
            (3, (2, 6), None),
        ] {
            // (Another terminal of the home renewed the sign-in, the
            // number it had, and the node takes its token and no other; or
            // the node takes none.)
            if let Some(token) = taken {
                the_home_says(&home, token, 4);
            }
            takes.now(&Vec::from_iter(taken));
            reads(&mut driver, &plugin, number, "query");
            let told = answered_within(&mut driver, &plugin, number, &lines, most).await;
            // (As a terminal's screen takes what it is told: once.)
            let led = std::mem::take(&mut driver.terminal(0).sign_in_not_taken);
            found.push((told, led, count(&lines, LOGIN_LINE)));
        }
        let told = Err(NOT_TAKEN.to_string());
        assert_eq!(
            found,
            [
                (told.clone(), true, 1),
                (Ok(psio::to_pssz(&ANSWER.to_vec())), false, 1),
                (told, true, 2)
            ]
        );
    }

    /// A VERDICT ONE DRIVER HEARD IS THE OTHER'S TOO. The first driver's
    /// read is refused, it signs in, and the read sent again with the token
    /// given is ANSWERED: the node's verdict on that token, heard by the
    /// first driver. Later the token's time is over. The second driver's
    /// read goes out with it (the holder's) and is refused: there IS a
    /// verdict on that token, so the read is not sent once more with it;
    /// the second driver signs in, once, and its read is answered with the
    /// token given then. Two sign-ins at the node, four reads, each with
    /// the token named here, nobody led. THE FAULT: a verdict kept by the
    /// driver that heard it (for the second there is none yet: its read
    /// goes once more with the refused token, and ends in the stop and the
    /// sign-in screen where one renewal was right).
    #[tokio::test]
    async fn a_verdict_one_driver_heard_is_the_other_drivers_too() {
        let takes = Takes::of(&[GIVEN]);
        let (mut one, plugin_one, home, played) =
            a_session_at_its_node("b-verdict", false, SignIn::Gives, &takes, true).await;
        let (mut two, plugin_two, _the_same_home) = a_second_driver(&one, &home);
        reads(&mut one, &plugin_one, 1, "query");
        let first = answered_within(&mut one, &plugin_one, 1, &played.lines, (1, 2)).await;
        takes.now(&[SECOND_GIVEN]);
        reads(&mut two, &plugin_two, 1, "query");
        let second = answered_within(&mut two, &plugin_two, 1, &played.lines, (2, 4)).await;
        let answer = psio::to_pssz(&ANSWER.to_vec());
        assert_eq!(
            (
                (first, second),
                count(&played.lines, LOGIN_LINE),
                the_tokens_reads_went_with(&played),
                (led_to(&one), led_to(&two))
            ),
            (
                (Ok(answer.clone()), Ok(answer)),
                2,
                went_with(&[OLD, FIRST_GIVEN, FIRST_GIVEN, SECOND_GIVEN]),
                ((false, false, false), (false, false, false))
            )
        );
    }

    /// ONE DRIVER'S RENEWAL WAKES THE OTHER DRIVER'S RESTING SOCKET. The
    /// key is locked. The second driver's plugin follows the head: its
    /// event socket connects with the token the session began with, the
    /// node closes it 4401, nothing can be signed, and the socket rests.
    /// The key is opened, and the FIRST driver's read is refused: it signs
    /// in, once, and its read is answered. THE SECOND DRIVER'S SOCKET
    /// CONNECTS WITH THE TOKEN GIVEN, AT ONCE: no plugin of its own asked
    /// for anything meanwhile. THE FAULT: a sign-in's answer told to the
    /// driver that made it alone (the other's socket rests until its next
    /// subscription); a driver told only while something of its own waits
    /// for the sign-in.
    #[tokio::test]
    async fn one_drivers_renewal_wakes_the_other_drivers_resting_socket() {
        let takes = Takes::of(&[GIVEN]);
        let (mut one, plugin_one, home, played, node) =
            a_session_before_its_socket("b-wakes", true, SignIn::Gives, &takes).await;
        let (mut two, plugin_two, _the_same_home) = a_second_driver(&one, &home);
        follows_the_head(&mut two, &plugin_two, "shop", 1);
        let rested = until(&mut two, &played, &node, (0, 1), rests).await;
        one.vault.unlock("alice", "a passphrase").unwrap();
        reads(&mut one, &plugin_one, 1, "query");
        let read = answered_within(&mut one, &plugin_one, 1, &played.lines, (1, 2)).await;
        let woke = until(&mut two, &played, &node, (1, 2), lives).await;
        assert_eq!(
            (
                (rested, woke),
                read,
                hellos(&node),
                count(&played.lines, LOGIN_LINE)
            ),
            (
                (true, true),
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                named(&[OLD, FIRST_GIVEN]),
                1
            )
        );
    }

    /// A SIGN-IN OUTLIVES THE DRIVER THAT BEGAN IT. The second driver's
    /// read is refused and its sign-in is at the node, unanswered; the
    /// first driver's read is refused and waits for that sign-in. Then the
    /// second driver ends (a carry's side is closed). When the node gives
    /// the token, THE FIRST DRIVER IS TOLD all the same: its read is sent
    /// again and answered. One sign-in at the node, three reads. And the
    /// holder's list of drivers had both while both were there, and has
    /// the first alone after the telling. THE FAULT: a sign-in's answer
    /// that reaches the others through the driver that began it (the first
    /// waits for good); a driver that ended kept on the list for good.
    #[tokio::test]
    async fn a_sign_in_whose_driver_ended_is_answered_to_the_driver_that_waits_for_it() {
        let takes = Takes::of(&[GIVEN]);
        let (mut one, plugin_one, home, mut played) =
            a_session_at_its_node("b-ended", false, SignIn::Held, &takes, true).await;
        let (mut two, plugin_two, _the_same_home) = a_second_driver(&one, &home);
        reads(&mut two, &plugin_two, 1, "query");
        let sign_in = the_read_held_back(&mut two, &mut played).await;
        reads(&mut one, &plugin_one, 1, "query");
        let waits = a_sign_in_is_under_way(&mut one).await;
        let on_the_holder =
            |driver: &Driver| driver.node.token.renewal(|_, shared| shared.drivers.len());
        let both = on_the_holder(&one);
        drop(two);
        the_sign_in_is_given(sign_in).await;
        let read = answered_within(&mut one, &plugin_one, 1, &played.lines, (1, 3)).await;
        assert_eq!(
            (
                waits,
                read,
                count(&played.lines, LOGIN_LINE),
                count(&played.lines, READ_LINE),
                (both, on_the_holder(&one))
            ),
            (true, Ok(psio::to_pssz(&ANSWER.to_vec())), 1, 3, (2, 1))
        );
    }

    /// WHAT IS REFUSED BEFORE AN ENDED SIGN-IN'S ANSWER IS READ WAITS FOR
    /// THAT ANSWER. Another driver on the holder is making a sign-in, and
    /// this driver's read, refused, waits for it. The sign-in ends (it
    /// could not be made): every driver on the holder is told, and this
    /// driver's loop has not read that yet when the node's close 4401 of
    /// its event connection is handled. NOTHING IS SIGNED FOR THE CLOSE:
    /// it waits with the read, two things in all AND BOTH FOR SIGN-IN 1,
    /// whose answer is on its way, and no sign-in is being made. THE
    /// FAULT: a sign-in begun in that instant, for an answer this driver
    /// was told already; a refusal let go of there; the close waiting
    /// under the number the next sign-in would have, which nobody makes.
    #[tokio::test]
    async fn what_is_refused_before_an_ended_sign_ins_answer_is_read_waits_for_that_answer() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, _played) =
            a_session_at_its_node("b-unread", false, SignIn::Gives, &takes, true).await;
        let holder = driver.node.token.clone();
        let (other, _others) = tokio::sync::mpsc::unbounded_channel();
        let (which, carried) = (None, Some(OLD.to_string()));
        let another_begins = Refused {
            driver: &other,
            which: &which,
            carried: &carried,
            with_the_files: false,
            hello: false,
        };
        holder.renewal(|held, shared| shared.road(held, &another_begins, true));
        reads(&mut driver, &plugin, 1, "query");
        a_sign_in_is_under_way(&mut driver).await;
        let answer = Renewed::NotMade("the node is stopping".to_string());
        keep_and_tell(&holder, 1, answer);
        driver.hello_not_taken(carried.clone());
        let signing = holder.renewal(|_, shared| shared.signing);
        assert_eq!((waited_for(&driver), signing), (vec![1, 1], false));
    }

    /// THE DRIVER RUNS UNTIL THE HOME'S SESSION FILE HAS `token`: whether
    /// it came to have it.
    async fn the_home_comes_to_say(driver: &mut Driver, home: &OwnHome, token: &str) -> bool {
        let says = || Session::load(&Home(home.0.clone())).token.as_deref() == Some(token);
        let end = Instant::now() + Duration::from_secs(60);
        while !says() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        says()
    }

    /// THE TRIAL OF A SESSION'S KEY KEEPS ITS TOKEN. A session opens with
    /// a token whose time is over, and its key is open: the trial of the
    /// key signs in, once, as it always did. THE TOKEN THE NODE GIVES IT IS
    /// THE SESSION'S FROM THEN ON: the home's file has it, with the number
    /// of the sign-in it had, and the session's first read carries it and
    /// is answered. One sign-in in all (two before: the trial's token was
    /// thrown away, and the read drew a renewal). AND NO "NO VERDICT YET"
    /// STANDS FOR IT: when its time is over, the next read refused with it
    /// is renewed for by one sign-in, quietly, and nobody is led. THE
    /// FAULT: the token dropped; "no verdict yet" set for it (its end
    /// leads to the sign-in screen where a renewal was right).
    #[tokio::test]
    async fn the_trial_of_a_sessions_key_keeps_its_token_and_the_first_read_carries_it() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, home, played) =
            a_session_at_its_node("trial-kept", false, SignIn::Gives, &takes, true).await;
        driver.check_key(KeyTrial::Due);
        let kept = the_home_comes_to_say(&mut driver, &home, FIRST_GIVEN).await;
        reads(&mut driver, &plugin, 1, "query");
        let first = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 1)).await;
        let number = Session::load(&Home(home.0.clone())).sign_in;
        let at_the_start = (count(&played.lines, LOGIN_LINE), number);
        takes.now(&[SECOND_GIVEN]);
        reads(&mut driver, &plugin, 2, "query");
        let later = answered_within(&mut driver, &plugin, 2, &played.lines, (2, 3)).await;
        let answer = psio::to_pssz(&ANSWER.to_vec());
        assert_eq!(
            (
                kept,
                first,
                at_the_start,
                later,
                count(&played.lines, LOGIN_LINE),
                the_tokens_reads_went_with(&played),
                led_to(&driver)
            ),
            (
                true,
                Ok(answer.clone()),
                (1, Some(4)),
                Ok(answer),
                2,
                went_with(&[FIRST_GIVEN, FIRST_GIVEN, SECOND_GIVEN]),
                (false, false, false)
            )
        );
    }

    /// THE TRIAL'S TOKEN IS THIS PROCESS'S OWN GIVEN ONE. The node takes no
    /// token. A read went out with the token the session opened with, and
    /// the node holds its answer back; the trial of the key signs in and
    /// its token is kept; then the node refuses the read. It is sent again
    /// with the trial's token, AS THIS PROCESS'S OWN, and the node refuses
    /// that too: the sign-in this process made did not help. The stop, the
    /// plugin is told, the terminal is led, and NO SECOND SIGN-IN IS MADE.
    /// THE FAULT: the trial's token kept as one of the home's file (its
    /// refusal draws a sign-in more).
    #[tokio::test]
    async fn the_trials_token_refused_on_a_send_again_is_a_renewal_that_did_not_help() {
        let takes = Takes::of(&[]);
        takes.the_next_reads_go(&[Then::Held]);
        let (mut driver, plugin, home, mut played) =
            a_session_at_its_node("trial-own", false, SignIn::Gives, &takes, true).await;
        reads(&mut driver, &plugin, 1, "query");
        let held = the_read_held_back(&mut driver, &mut played).await;
        driver.check_key(KeyTrial::Due);
        let kept = the_home_comes_to_say(&mut driver, &home, FIRST_GIVEN).await;
        let_go(held, false).await;
        let read = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        assert_eq!(
            (
                kept,
                read,
                count(&played.lines, LOGIN_LINE),
                the_tokens_reads_went_with(&played),
                led_to(&driver)
            ),
            (
                true,
                Err(NOT_TAKEN.to_string()),
                1,
                went_with(&[OLD, FIRST_GIVEN]),
                (false, false, true)
            )
        );
    }

    /// THE KEEPING ITSELF ([`Trial::keep`]), with no node: what the holder
    /// has, and what the home's file has, with the number of its sign-in.
    /// DROPPED WHERE THE HOLDER MOVED: a trial begins, and before its
    /// token comes another terminal's renewal is taken from the home's
    /// file. The trial's token is dropped: the holder and the file keep
    /// the other terminal's. KEPT WHERE IT DID NOT: a trial that begins
    /// then keeps its token: the holder has it, and the file has it under
    /// the number it had. NO "NO VERDICT YET" PASSES TO IT: a renewal of
    /// this process's gave a token nothing is known of yet, and a trial
    /// keeps another in its place: a read refused with the trial's token
    /// comes to a sign-in, not to one more send. THE FAULT: the trial's
    /// token kept whatever the holder has by then; the file written
    /// though the token was dropped; the holder, or the file, left
    /// without it; the number moved; "no verdict yet" left standing.
    #[test]
    fn a_trials_token_is_kept_where_the_holder_did_not_move_and_ends_no_verdict_yet() {
        let (mut driver, home) = a_noted_session("trial-keeps");
        let state = |driver: &Driver| {
            let file = Session::load(&Home(home.0.clone()));
            (driver.node.token.get(), file.token, file.sign_in)
        };
        let a_trial = |driver: &mut Driver| driver.trial().expect("the session is not over");
        let trial = a_trial(&mut driver);
        the_home_says(&home, "another-terminals", 4);
        driver.look_at_session();
        trial.keep(FIRST_GIVEN);
        let dropped = state(&driver);
        a_trial(&mut driver).keep(FIRST_GIVEN);
        let kept = state(&driver);
        let holder = driver.node.token.clone();
        keep_and_tell(&holder, 1, Renewed::Token("a-renewals".to_string()));
        // (A renewal writes its token to the home's file too, and a trial
        // looks at that file before it begins.)
        the_home_says(&home, "a-renewals", 4);
        a_trial(&mut driver).keep(SECOND_GIVEN);
        let (which, carried) = (driver.own_sign_in(), Some(SECOND_GIVEN.to_string()));
        let refused = Refused {
            driver: &driver.tx,
            which: &which,
            carried: &carried,
            with_the_files: false,
            hello: false,
        };
        let road = holder.renewal(|held, shared| shared.road(held, &refused, false));
        let other = || Some("another-terminals".to_string());
        let first = || Some(FIRST_GIVEN.to_string());
        assert_eq!(
            (dropped, kept, road),
            (
                (other(), other(), Some(4)),
                (first(), first(), Some(4)),
                Road::SignIn(1)
            )
        );
    }

    /// The trial of this session's key, as [`Driver::check_key`] takes it
    /// before it asks the node anything. None: no trial is made.
    fn the_trial(driver: &mut Driver) -> Option<Trial> {
        driver.trial()
    }

    /// NO TRIAL FOR A SESSION THAT IS OVER. A person signed in again on
    /// the home, as the same account with the same key, AND THIS DRIVER
    /// HAS NOT LOOKED YET when a terminal opens. The trial of the key
    /// looks at the home's session first, as a transaction does before it
    /// reaches the key: the session is over, and NO TRIAL IS MADE. The
    /// node is asked nothing, nothing is signed and nothing is kept: the
    /// holder has the token it had, and the home's file keeps the
    /// person's token and number. THE FAULT: a trial made for a session
    /// that is over. With the look left out, its token comes to the
    /// holder; with the look made and its answer not taken, its token is
    /// written over the person's new sign-in too. (What a trial that is
    /// made does with the token the node gives it is played here by the
    /// keeping itself.)
    #[test]
    fn no_trial_is_made_for_a_session_that_is_over() {
        let (mut driver, home) = a_noted_session("trial-over");
        the_home_says(&home, "a-persons-new", 5);
        let trial = the_trial(&mut driver);
        if let Some(trial) = &trial {
            trial.keep(FIRST_GIVEN);
        }
        let held = driver.node.token.get();
        let file = Session::load(&Home(home.0.clone()));
        assert_eq!(
            (
                trial.is_none(),
                held.as_deref(),
                file.token.as_deref(),
                file.sign_in
            ),
            (true, Some(OLD), Some("a-persons-new"), Some(5))
        );
    }

    /// How many things of this driver's wait for a sign-in's answer.
    fn how_many_wait(driver: &Driver) -> usize {
        driver.renewal.waiting.len()
    }

    /// THE SIGN-IN THAT IS BEING MADE AT `holder` ENDS with `outcome`, as
    /// whatever made it ends it ([`keep_and_tell`]).
    fn the_sign_in_being_made_ends(holder: &Held, outcome: Renewed) {
        let number = holder.renewal(|_, shared| shared.sign_ins);
        keep_and_tell(holder, number, outcome)
    }

    /// The numbers of the sign-ins this driver's things wait for, in the
    /// order they came to wait.
    fn waited_for(driver: &Driver) -> Vec<u64> {
        let waiting = driver.renewal.waiting.iter();
        waiting.map(|(number, _)| *number).collect()
    }

    /// AN ANSWER TAKES ONLY WHAT WAITS FOR ITS OWN SIGN-IN. This driver is
    /// on the holder's list (a look of its own, which began nothing) and
    /// nothing of its own waits. Another driver's sign-in is made and
    /// ends: it could not be made. Every driver on the list is told, and
    /// this driver's loop has not read that yet when the node's close
    /// 4401 of its event connection is handled: no sign-in is being made,
    /// so THIS DRIVER BEGINS ITS OWN, and the connection waits for it.
    /// Then its loop reads the other sign-in's answer, in one step, which
    /// no clock ends: the answer is there. THE CONNECTION STILL WAITS, for
    /// the sign-in that is still at the node, and the socket does not
    /// rest. When the node gives that sign-in its token, the connection is
    /// made again with it, as this process's own, and nothing waits. THE
    /// FAULT: an answer that takes whatever waits (the socket rests, "not
    /// live", while its own sign-in is on its way); an answer that leaves
    /// what waits for it.
    #[tokio::test]
    async fn another_sign_ins_answer_leaves_what_waits_for_this_drivers_own() {
        let takes = Takes::of(&[]);
        let (mut driver, _plugin, _home, mut played) =
            a_session_at_its_node("n-own", false, SignIn::Held, &takes, true).await;
        let holder = driver.node.token.clone();
        let (other, _others) = tokio::sync::mpsc::unbounded_channel();
        let (which, carried) = (driver.own_sign_in(), Some(OLD.to_string()));
        let look = |driver: &tokio::sync::mpsc::UnboundedSender<Msg>, begins| {
            let refused = Refused {
                driver,
                which: &which,
                carried: &carried,
                with_the_files: false,
                hello: false,
            };
            holder.renewal(|held, shared| shared.road(held, &refused, begins));
        };
        look(&driver.tx, false);
        look(&other, true);
        let answer = Renewed::NotMade("the node is stopping".to_string());
        the_sign_in_being_made_ends(&holder, answer);
        driver.hello_not_taken(carried.clone());
        let handled = driver.step(Duration::from_secs(60)).await;
        let signing = holder.renewal(|_, shared| shared.signing);
        let said = not_live(&driver).map(str::to_string);
        let then = (handled, how_many_wait(&driver), signing, said);
        let sign_in = the_read_held_back(&mut driver, &mut played).await;
        the_sign_in_is_given(sign_in).await;
        let end = Instant::now() + Duration::from_secs(60);
        while driver.renewal.hello.is_none() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let as_our_own = driver.renewal.hello == Some(Again::OurOwn);
        let after = (driver.node.token.get(), how_many_wait(&driver), as_our_own);
        assert_eq!(
            (then, after),
            (
                (true, 1, true, None),
                (Some(FIRST_GIVEN.to_string()), 0, true)
            )
        );
    }

    /// EACH THING THAT WAITS IS ANSWERED BY ITS OWN SIGN-IN, whichever the
    /// driver's last one waits for. Another driver's sign-in (1) is being
    /// made, and this driver's read, refused, waits for it. It ends: it
    /// could not be made. Before this driver's loop reads that, the other
    /// driver begins the next (2), and the node's close 4401 of this
    /// driver's event connection is handled: THE CONNECTION WAITS FOR 2,
    /// THE READ STILL FOR 1. The loop reads the answer of 1, in one step,
    /// which no clock ends: THE READ IS TOLD, and the connection still
    /// waits; the socket does not rest. The answer of 2 is a token: the
    /// connection is made again with it, as this process's own, and
    /// nothing waits. THE FAULT: one number for all that a driver has
    /// waiting (the read told by the wrong answer, or left for one that
    /// was given already); every sign-in numbered alike; a wait under the
    /// number of a sign-in not begun; an answer that takes whatever waits,
    /// or leaves what waits for it.
    #[tokio::test]
    async fn each_thing_that_waits_is_answered_by_its_own_sign_in() {
        let takes = Takes::of(&[]);
        let (mut driver, plugin, _home, _played) =
            a_session_at_its_node("n-each", false, SignIn::Held, &takes, true).await;
        let holder = driver.node.token.clone();
        let (other, _others) = tokio::sync::mpsc::unbounded_channel();
        let (which, carried) = (driver.own_sign_in(), Some(OLD.to_string()));
        let another_begins = || {
            let refused = Refused {
                driver: &other,
                which: &which,
                carried: &carried,
                with_the_files: false,
                hello: false,
            };
            holder.renewal(|held, shared| shared.road(held, &refused, true));
        };
        another_begins();
        reads(&mut driver, &plugin, 1, "query");
        a_sign_in_is_under_way(&mut driver).await;
        let answer = Renewed::NotMade("the node is stopping".to_string());
        keep_and_tell(&holder, 1, answer);
        another_begins();
        driver.hello_not_taken(carried.clone());
        let both = waited_for(&driver);
        let handled = driver.step(Duration::from_secs(60)).await;
        let said = not_live(&driver).map(str::to_string);
        let first = (handled, the_answer(&plugin, 1), waited_for(&driver), said);
        keep_and_tell(&holder, 2, Renewed::Token(FIRST_GIVEN.to_string()));
        driver.step(Duration::from_secs(60)).await;
        let as_our_own = driver.renewal.hello == Some(Again::OurOwn);
        let second = (waited_for(&driver), as_our_own);
        assert_eq!(
            (both, first, second),
            (
                vec![1, 2],
                (true, Err(NOT_TAKEN.to_string()), vec![2], None),
                (vec![], true)
            )
        );
    }

    // -----------------------------------------------------------------
    // An app's file refused for the sign-in ([`Driver::fetched`])

    /// What a person reads where an app's file ended in the sign-in: that
    /// the network no longer takes it; and that the key was replaced.
    const THE_SIGN_IN_IS_NOT_TAKEN: &str = "the network no longer takes this sign-in";
    const THE_KEY_WAS_REPLACED: &str = "this account's key was replaced; sign in again";

    /// What ends a test's node that runs apart ([`a_node_apart`]): the
    /// node's thread ends when this is dropped.
    type Apart = tokio::sync::oneshot::Sender<()>;

    /// THE NODE OF A TEST ON A THREAD OF ITS OWN, served there by a runtime
    /// of its own ([`a_node_that_no_longer_takes_the_token`]). An app's
    /// file is fetched WHILE THE DRIVER'S OWN THREAD WAITS FOR IT, and so
    /// is the sign-in such a fetch comes to: a node the test's own thread
    /// serves would answer neither.
    fn a_node_apart(record: Vec<u8>, sign_in: SignIn, takes: Takes) -> (Node, Played, Apart) {
        let (made, comes) = std::sync::mpsc::channel();
        let (apart, ended) = tokio::sync::oneshot::channel::<()>();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let node = a_node_that_no_longer_takes_the_token(record, sign_in, takes).await;
                let _ = made.send(node);
                let _ = ended.await;
            })
        });
        let (node, played) = comes.recv().unwrap();
        (node, played, apart)
    }

    /// ALICE'S SESSION, FOR A TEST THAT HAS AN APP'S FILE FETCHED: as
    /// [`a_session_at_its_node`] has it, noted, AT A NODE THAT RUNS APART
    /// ([`a_node_apart`]), which the apps' own way to the node names too.
    fn a_session_that_fetches(
        name: &str,
        locked: bool,
        sign_in: SignIn,
        takes: &Takes,
    ) -> (Driver, OwnHome, Played, Apart) {
        let (driver, _plugin, home, played, apart) = a_session_apart(name, locked, sign_in, takes);
        (driver, home, played, apart)
    }

    /// [`a_session_that_fetches`], with shop's plugin.
    fn a_session_apart(
        name: &str,
        locked: bool,
        sign_in: SignIn,
        takes: &Takes,
    ) -> (Driver, Fake, OwnHome, Played, Apart) {
        let (mut driver, plugin, home) = a_driver(&format!("renewal-{name}"), false);
        match locked {
            true => has_a_locked_key(&mut driver, &home),
            false => alice_can_sign(&mut driver, &home),
        }
        let record = the_users_record(&driver);
        let (mut node, played, apart) = a_node_apart(record, sign_in, takes.clone());
        node.token = driver.node.token.clone();
        node.token.set(Some(OLD.to_string()));
        driver.node = node;
        the_home_says(&home, OLD, 4);
        driver.note_session();
        apps_reach_the_node(&mut driver);
        (driver, plugin, home, played, apart)
    }

    /// Whether shop's site gave its view file, as a list of apps asks for
    /// it (nothing is started).
    fn shop_has_a_view(driver: &mut Driver) -> bool {
        matches!(driver.has("shop", VIEW_FILE), Ok(true))
    }

    /// Why shop's view was not fetched, in the words a person is given.
    fn why_shop_has_no_view(driver: &mut Driver) -> String {
        match driver.view("shop") {
            Ok(_) => "it was fetched".to_string(),
            Err(error) => format!("{error:#}"),
        }
    }

    /// The same of shop's client plugin.
    fn why_shop_has_no_plugin(driver: &mut Driver) -> String {
        match driver.plugin("shop") {
            Ok(_) => "it was fetched".to_string(),
            Err(error) => format!("{error:#}"),
        }
    }

    /// The apps of `candidates` a home screen lists (those whose site gives
    /// a view file), each asked in its turn; and the sentence the list
    /// ended with, where it ended before its last candidate.
    fn the_list_of(driver: &mut Driver, candidates: &[&str]) -> (Vec<String>, Option<String>) {
        let (listed, ended, _) = the_list_for_an_open(driver, candidates);
        (listed, ended)
    }

    /// [`the_list_of`], and what the list hands the open it is made for, of
    /// the trial of the session's key.
    fn the_list_for_an_open(
        driver: &mut Driver,
        candidates: &[&str],
    ) -> (Vec<String>, Option<String>, KeyTrial) {
        driver.with_a_view(candidates.iter().map(|app| app.to_string()).collect())
    }

    /// How often a sign-in was asked of the node.
    fn sign_ins(played: &Played) -> usize {
        count(&played.lines, LOGIN_LINE)
    }

    /// AN APP'S FILE REFUSED FOR THE SIGN-IN GOES THE ROAD OF A READ:
    /// RENEWED ONCE, AND THE FILE FETCHED. The session's token is one the
    /// node no longer takes, and alice's key is open. Shop's view file is
    /// asked for, as a list of apps asks: the node answers 401. The host
    /// signs in again, ONCE, and asks for the file once more with the
    /// token the node gave: the file is there. The home's file has that
    /// token, nobody is led anywhere, and the file's answer is the verdict
    /// on the token: "no verdict yet" is over. The next file goes out
    /// once, with that token. THE FAULT: the site's bare 401 (shop is not
    /// listed); the file not asked for again; its answer taken for no
    /// verdict.
    #[test]
    fn an_apps_file_refused_for_the_sign_in_is_fetched_once_more_after_one_sign_in() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, home, played, _apart) =
            a_session_that_fetches("f-renewed", false, SignIn::Gives, &takes);
        let fetched = [shop_has_a_view(&mut driver), shop_has_a_view(&mut driver)];
        let no_verdict = driver.node.token.renewal(|_, shared| shared.no_verdict);
        assert_eq!(
            (
                fetched,
                the_views_tokens(&played),
                sign_ins(&played),
                Session::load(&Home(home.0.clone())).token,
                no_verdict,
                led_to(&driver)
            ),
            (
                [true, true],
                went_with(&[OLD, FIRST_GIVEN, FIRST_GIVEN]),
                1,
                Some(FIRST_GIVEN.to_string()),
                false,
                (false, false, false)
            )
        );
    }

    /// A LOCKED KEY: NOTHING IS SIGNED, NOBODY IS ASKED, THE TERMINAL IS
    /// LED, and the person reads that the network no longer takes the
    /// sign-in. The file went out once. THE FAULT: the site's bare "401
    /// Unauthorized"; a terminal that is not led to the sign-in.
    #[test]
    fn an_apps_file_refused_with_the_key_locked_leads_and_signs_nothing() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-locked", true, SignIn::Gives, &takes);
        let why = why_shop_has_no_view(&mut driver);
        assert_eq!(
            (
                why.as_str(),
                the_views_tokens(&played),
                sign_ins(&played),
                led_to(&driver)
            ),
            (
                THE_SIGN_IN_IS_NOT_TAKEN,
                went_with(&[OLD]),
                0,
                (false, false, true)
            )
        );
    }

    /// THE NODE REFUSES THE SIGN-IN: the key is not the account's any more.
    /// The person reads that the key was replaced, and the terminal is
    /// told so (which brings up its sign-in screen). One sign-in was
    /// tried, and the file went out once. THE FAULT: told as a sign-in
    /// that could not be made; the terminal not told.
    #[test]
    fn an_apps_file_refused_and_the_sign_in_refused_says_the_key_was_replaced() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-replaced", false, SignIn::Refuses, &takes);
        let why = why_shop_has_no_view(&mut driver);
        assert_eq!(
            (
                why.as_str(),
                the_views_tokens(&played),
                sign_ins(&played),
                led_to(&driver)
            ),
            (
                THE_KEY_WAS_REPLACED,
                went_with(&[OLD]),
                1,
                (false, true, false)
            )
        );
    }

    /// THE SIGN-IN COULD NOT BE MADE, and nothing says the key is not the
    /// account's (the node fails it for a reason of its own): the person
    /// reads that the network no longer takes the sign-in, NOBODY IS LED,
    /// and nothing is kept. THE FAULT: told as a key that was replaced.
    #[test]
    fn an_apps_file_refused_and_no_sign_in_made_is_told_and_nobody_is_led() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-not-made", false, SignIn::Fails, &takes);
        let why = why_shop_has_no_view(&mut driver);
        assert_eq!(
            (
                why.as_str(),
                the_views_tokens(&played),
                sign_ins(&played),
                driver.node.token.get().as_deref(),
                led_to(&driver)
            ),
            (
                THE_SIGN_IN_IS_NOT_TAKEN,
                went_with(&[OLD]),
                1,
                Some(OLD),
                (false, false, false)
            )
        );
    }

    /// A RENEWAL THAT DID NOT HELP, FOUND BY A FILE. The node gives a token
    /// at the sign-in and takes none. The file is refused, the host signs
    /// in once, the file goes out once more with the token given and is
    /// refused again: THE STOP. The person reads that the network no
    /// longer takes the sign-in, and the terminal is led. THE NEXT FILE
    /// GOES OUT ONCE AND NOTHING IS SIGNED FOR IT. THE FAULT: no stop set
    /// (the next file is sent once more, or signed for again).
    #[test]
    fn an_apps_file_refused_again_with_the_token_given_is_the_stop() {
        let takes = Takes::of(&[]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-no-help", false, SignIn::Gives, &takes);
        let first = why_shop_has_no_view(&mut driver);
        let led = led_to(&driver);
        let next = why_shop_has_no_view(&mut driver);
        assert_eq!(
            (
                [first.as_str(), next.as_str()],
                the_views_tokens(&played),
                sign_ins(&played),
                led
            ),
            (
                [THE_SIGN_IN_IS_NOT_TAKEN; 2],
                went_with(&[OLD, FIRST_GIVEN, FIRST_GIVEN]),
                1,
                (false, false, true)
            )
        );
    }

    /// NOTHING IS SIGNED FOR A SESSION THAT IS OVER. A person signed in
    /// again on the home, and this driver has not looked yet when shop's
    /// file is refused. The home's session is looked at first, as before a
    /// transaction reaches the key: the session is over. No sign-in is
    /// made, the holder has the token it had, and the home's file keeps
    /// the person's token and number. THE FAULT: the look left out (a
    /// sign-in by the key of who was signed in).
    #[test]
    fn an_apps_file_refused_for_a_session_that_is_over_signs_nothing() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, home, played, _apart) =
            a_session_that_fetches("f-over", false, SignIn::Gives, &takes);
        the_home_says(&home, "a-persons-new", 5);
        let why = why_shop_has_no_view(&mut driver);
        let file = Session::load(&Home(home.0.clone()));
        assert_eq!(
            (
                why.as_str(),
                the_views_tokens(&played),
                sign_ins(&played),
                driver.node.token.get().as_deref(),
                (file.token.as_deref(), file.sign_in)
            ),
            (
                THE_SIGN_IN_IS_NOT_TAKEN,
                went_with(&[OLD]),
                0,
                Some(OLD),
                (Some("a-persons-new"), Some(5))
            )
        );
    }

    /// ANOTHER TERMINAL RENEWED THE SIGN-IN MEANWHILE: the home's file has
    /// its token, which the node takes, and this driver has not looked.
    /// Shop's file is refused with the token the session began with; the
    /// look takes the other terminal's, the file goes out once more with
    /// that one and is there. NOTHING IS SIGNED. THE FAULT: a sign-in of
    /// this process's own where a token of the file's was untried.
    #[test]
    fn an_apps_file_refused_goes_again_with_another_terminals_token_and_no_sign_in() {
        let takes = Takes::of(&["another-terminals"]);
        let (mut driver, home, played, _apart) =
            a_session_that_fetches("f-the-files", false, SignIn::Gives, &takes);
        the_home_says(&home, "another-terminals", 4);
        let fetched = shop_has_a_view(&mut driver);
        assert_eq!(
            (fetched, the_views_tokens(&played), sign_ins(&played)),
            (true, went_with(&[OLD, "another-terminals"]), 0)
        );
    }

    /// AN APP'S FILE GOES OUT THREE TIMES AT MOST. Another terminal's token
    /// is in the home's file, and the node takes neither that one nor the
    /// next the other terminal writes WHILE the file is asked for with the
    /// first. The file goes out with the token the session began with,
    /// then with the file's; refused again, it does not go with the file's
    /// next: this process signs in, once, and the file goes out with its
    /// own token, for the last time. THE FAULT: a file sent again with
    /// each token another terminal writes, for as long as they come.
    #[test]
    fn an_apps_file_refused_goes_out_three_times_at_most() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, home, played, _apart) =
            a_session_that_fetches("f-three", false, SignIn::Gives, &takes);
        the_home_says(&home, "another-terminals-1", 4);
        let (dir, asked) = (home.0.clone(), AtomicUsize::new(0));
        takes.at_each_read(move || {
            if asked.fetch_add(1, Ordering::SeqCst) == 1 {
                the_home_at_says(&dir, "another-terminals-2", 4);
            }
        });
        let fetched = shop_has_a_view(&mut driver);
        assert_eq!(
            (fetched, the_views_tokens(&played), sign_ins(&played)),
            (
                true,
                went_with(&[OLD, "another-terminals-1", FIRST_GIVEN]),
                1
            )
        );
    }

    /// ONE SIGN-IN AT A TIME, ACROSS A FETCH. Another driver on the holder
    /// began a sign-in, which is being made, when shop's file is refused.
    /// THE FETCH WAITS FOR THAT SIGN-IN and makes none: when it is given
    /// its token (here: once the fetch waits for it, which the holder's
    /// list shows), the file goes out once more with that token and is
    /// there. No sign-in was asked of the node by this driver. THE FAULT: a
    /// fetch that does not wait (told at once, or a sign-in beside the one
    /// being made).
    #[test]
    fn an_apps_file_refused_waits_for_the_sign_in_that_is_being_made() {
        let takes = Takes::of(&["another-drivers"]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-waits", false, SignIn::Gives, &takes);
        let holder = driver.node.token.clone();
        let (other, _others) = tokio::sync::mpsc::unbounded_channel();
        let (which, carried) = (driver.own_sign_in(), Some(OLD.to_string()));
        let refused = Refused {
            driver: &other,
            which: &which,
            carried: &carried,
            with_the_files: false,
            hello: false,
        };
        let begun = holder.renewal(|held, shared| shared.road(held, &refused, true));
        // The other driver's sign-in ends once this driver's fetch waits
        // for it; or never, where the fetch came back without waiting.
        let came_back = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ends = {
            let (holder, came_back) = (holder.clone(), came_back.clone());
            std::thread::spawn(move || loop {
                if holder.renewal(|_, shared| shared.drivers.len()) > 1 {
                    let token = Renewed::Token("another-drivers".to_string());
                    keep_and_tell(&holder, 1, token);
                    return true;
                }
                if came_back.load(Ordering::SeqCst) {
                    return false;
                }
                std::thread::yield_now();
            })
        };
        let fetched = shop_has_a_view(&mut driver);
        came_back.store(true, Ordering::SeqCst);
        let waited = ends.join().unwrap_or(false);
        assert_eq!(
            (
                begun,
                waited,
                fetched,
                the_views_tokens(&played),
                sign_ins(&played)
            ),
            (
                Road::SignIn(1),
                true,
                true,
                went_with(&[OLD, "another-drivers"]),
                0
            )
        );
    }

    /// THE ROAD OF A REFUSAL AT `holder`, for a driver whose channel is
    /// `driver`, refused with the token held ([`Shared::road`]). `begins`:
    /// where it comes to a sign-in, that one is being made from here on.
    fn the_road(
        holder: &Held,
        driver: &tokio::sync::mpsc::UnboundedSender<Msg>,
        begins: bool,
    ) -> Road {
        let (which, carried) = (None, holder.get());
        let refused = Refused {
            driver,
            which: &which,
            carried: &carried,
            with_the_files: false,
            hello: false,
        };
        holder.renewal(|held, shared| shared.road(held, &refused, begins))
    }

    /// What a driver on a holder's list was told of sign-ins, in the order
    /// told: each answer under its sign-in's number. `why`: a "not made"
    /// with its reason.
    fn told_of_sign_ins(
        hears: &mut tokio::sync::mpsc::UnboundedReceiver<Msg>,
        why: bool,
    ) -> Vec<String> {
        let mut told = Vec::new();
        while let Ok(message) = hears.try_recv() {
            told.push(match message {
                Msg::Renewed(number, Renewed::Token(token)) => {
                    format!("{number}: the token {token}")
                }
                Msg::Renewed(number, Renewed::Refused) => format!("{number}: refused"),
                Msg::Renewed(number, Renewed::NotMade(reason)) if why => {
                    format!("{number}: not made: {reason}")
                }
                Msg::Renewed(number, Renewed::NotMade(_)) => format!("{number}: not made"),
                _ => "something else".to_string(),
            });
        }
        told
    }

    /// WHATEVER MAKES A SIGN-IN OWES THE HOLDER ITS ANSWER, AND ONE THAT
    /// ENDS WITHOUT TELLING IS TOLD AS "COULD NOT BE MADE". A sign-in is
    /// begun at a holder: it is being made. What its maker was handed is
    /// dropped untold, as at the end of a thread that panicked. The driver
    /// on the holder's list is told ONCE, under the sign-in's number, that
    /// it was not made, and why; nothing is being made after, the token
    /// held is as it was, and the next refusal comes to a sign-in of its
    /// own, the second. THE FAULT: nothing told at the maker's end: the
    /// sign-in stays "being made" for good, and whatever is refused from
    /// then on waits for it.
    #[test]
    fn a_sign_in_whose_maker_ends_untold_is_told_as_not_made_and_none_is_being_made_after() {
        let holder = Held::default();
        holder.set(Some(OLD.to_string()));
        let (driver, mut hears) = tokio::sync::mpsc::unbounded_channel();
        let begun = the_road(&holder, &driver, true);
        let owed = Owed::of(holder.clone(), 1);
        let being_made = holder.renewal(|_, shared| shared.signing);
        drop(owed);
        let after = holder.renewal(|held, shared| (shared.signing, held.clone()));
        assert_eq!(
            (
                begun,
                being_made,
                told_of_sign_ins(&mut hears, true),
                after,
                the_road(&holder, &driver, false)
            ),
            (
                Road::SignIn(1),
                true,
                vec!["1: not made: whatever made the sign-in ended without its answer".to_string()],
                (false, Some(OLD.to_string())),
                Road::SignIn(2)
            )
        );
    }

    /// A SIGN-IN'S ANSWER IS TOLD ONCE. Its maker tells the token the node
    /// gave, and ends. The driver on the holder's list heard one answer,
    /// the token; the holder has it, and nothing is being made. THE FAULT:
    /// "could not be made" told at the maker's end after its answer: a
    /// second word, which would end "being made" for a sign-in begun in
    /// between.
    #[test]
    fn a_sign_ins_answer_is_told_once_and_its_makers_end_says_nothing_more() {
        let holder = Held::default();
        holder.set(Some(OLD.to_string()));
        let (driver, mut hears) = tokio::sync::mpsc::unbounded_channel();
        let begun = the_road(&holder, &driver, true);
        Owed::of(holder.clone(), 1).tell(Renewed::Token(FIRST_GIVEN.to_string()));
        assert_eq!(
            (
                begun,
                told_of_sign_ins(&mut hears, false),
                holder.renewal(|held, shared| (shared.signing, held.clone()))
            ),
            (
                Road::SignIn(1),
                vec![format!("1: the token {FIRST_GIVEN}")],
                (false, Some(FIRST_GIVEN.to_string()))
            )
        );
    }

    /// A FETCH THAT WAITS FOR A SIGN-IN WHOSE MAKER ENDS BY A PANIC COMES
    /// BACK. Another driver on the holder began a sign-in, which is being
    /// made, when shop's file is refused: the fetch waits for it, and this
    /// driver's own thread with it. THE MAKER'S THREAD PANICS, the answer
    /// it owes in its hands (a thread of the test's own, once the fetch
    /// waits, which the holder's list shows). The fetch comes back: its
    /// person reads that the network no longer takes the sign-in, the file
    /// went out once, no sign-in was asked of the node and nobody is led.
    /// (THE TEST'S OWN WORD AFTER THE PANIC, "refused" under the same
    /// number, is there so that the fault is a red and not a wait for
    /// ever: a fetch that heard nothing at the maker's end hears that.)
    /// THE FAULT: nothing told at the maker's end: the driver's own thread
    /// waits for good; here it reads that the key was replaced.
    #[test]
    fn an_apps_file_that_waits_for_a_sign_in_whose_maker_panics_comes_back_told() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-untold", false, SignIn::Gives, &takes);
        let holder = driver.node.token.clone();
        let (other, _others) = tokio::sync::mpsc::unbounded_channel();
        let begun = the_road(&holder, &other, true);
        let owed = Owed::of(holder.clone(), 1);
        let came_back = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ends = {
            let (holder, came_back) = (holder.clone(), came_back.clone());
            std::thread::spawn(move || loop {
                if holder.renewal(|_, shared| shared.drivers.len()) > 1 {
                    let maker = std::thread::spawn(move || {
                        let _owed = owed;
                        panic!("a sign-in's maker ends by a panic: a test's own");
                    });
                    let panicked = maker.join().is_err();
                    keep_and_tell(&holder, 1, Renewed::Refused);
                    return panicked;
                }
                if came_back.load(Ordering::SeqCst) {
                    return false;
                }
                std::thread::yield_now();
            })
        };
        let why = why_shop_has_no_view(&mut driver);
        came_back.store(true, Ordering::SeqCst);
        let waited = ends.join().unwrap_or(false);
        assert_eq!(
            (
                begun,
                waited,
                why.as_str(),
                the_views_tokens(&played),
                sign_ins(&played),
                led_to(&driver)
            ),
            (
                Road::SignIn(1),
                true,
                THE_SIGN_IN_IS_NOT_TAKEN,
                went_with(&[OLD]),
                0,
                (false, false, false)
            )
        );
    }

    /// A GUEST'S SIGN-IN IS A TASK ON ITS DRIVER'S RUNTIME, AND ITS ANSWER
    /// IS OWED FROM BEFORE THE TASK RUNS. A guest's sign-in is begun at the
    /// holder and made ([`Driver::renew`]): it is being made. The runtime
    /// ends before the task ever ran, and drops it. The driver on the
    /// holder's list is told that the sign-in was not made, and nothing is
    /// being made after. THE FAULT: what is owed made by the task itself,
    /// when it first runs: a task dropped before that leaves the sign-in
    /// "being made" for good.
    #[test]
    fn a_guests_sign_in_whose_task_is_dropped_before_it_ran_is_told_as_not_made() {
        let (mut driver, _plugin, _home) = a_driver("renewal-g-dropped", false);
        let holder = driver.node.token.clone();
        holder.set(Some(A_GUESTS.to_string()));
        let (list, mut hears) = tokio::sync::mpsc::unbounded_channel();
        let begun = the_road(&holder, &list, true);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        {
            let _within = runtime.enter();
            driver.renew(By::AGuest, None, 1);
        }
        let being_made = holder.renewal(|_, shared| shared.signing);
        drop(runtime);
        assert_eq!(
            (
                begun,
                being_made,
                told_of_sign_ins(&mut hears, false),
                holder.renewal(|_, shared| shared.signing)
            ),
            (
                Road::SignIn(1),
                true,
                vec!["1: not made".to_string()],
                false
            )
        );
    }

    /// NOBODY IS SIGNED IN: AS BEFORE. The session holds a guest's token
    /// the node does not take, and the node would give another for the
    /// asking. Shop's file is refused: the person reads the site's own
    /// status, the file went out once, and no guest's token is asked for.
    /// THE FAULT: a guest told that the network no longer takes "this
    /// sign-in"; a guest's fetch on the road at all.
    #[test]
    fn an_apps_file_refused_where_nobody_is_signed_in_is_as_before() {
        let dir = std::env::temp_dir().join(format!(
            "psicl-driver-test-{}-renewal-f-guest",
            std::process::id()
        ));
        let (mut driver, _plugin, _home) = a_driver_at(dir, false, "", "shop");
        let takes = Takes::of(&[GUEST_GIVEN]);
        let (mut node, played, _apart) = a_node_apart(Vec::new(), SignIn::Gives, takes);
        node.token = driver.node.token.clone();
        node.token.set(Some(A_GUESTS.to_string()));
        driver.node = node;
        apps_reach_the_node(&mut driver);
        let why = why_shop_has_no_view(&mut driver);
        assert_eq!(
            (
                why.as_str(),
                the_views_tokens(&played),
                count(&played.lines, GUEST_LINE),
                sign_ins(&played)
            ),
            (
                "shop has no terminal view: shop/cli/cli.wasm: 401 Unauthorized",
                went_with(&[A_GUESTS]),
                0,
                0
            )
        );
    }

    /// THE SESSION NAMES NO KEY: there is no sign-in of the home's to
    /// renew. The person reads that the network no longer takes the
    /// sign-in; nothing is signed, and NOBODY IS LED (a key that is locked
    /// leads: there is none here). THE FAULT: led as for a locked key.
    #[test]
    fn an_apps_file_refused_where_the_session_names_no_key_is_told_and_nobody_is_led() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-no-key", false, SignIn::Gives, &takes);
        driver.key = None;
        let why = why_shop_has_no_view(&mut driver);
        assert_eq!(
            (
                why.as_str(),
                the_views_tokens(&played),
                sign_ins(&played),
                led_to(&driver)
            ),
            (
                THE_SIGN_IN_IS_NOT_TAKEN,
                went_with(&[OLD]),
                0,
                (false, false, false)
            )
        );
    }

    /// A FILE ITS SITE DOES NOT HAVE IS NO MATTER OF THE SIGN-IN. The node
    /// has no plugin file for shop: 404. The person reads what was always
    /// read, the file went out once, and nothing is signed. THE FAULT:
    /// every status that is no success taken for the sign-in's.
    #[test]
    fn an_apps_file_refused_for_another_reason_stays_what_it_was() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-404", false, SignIn::Gives, &takes);
        let why = why_shop_has_no_plugin(&mut driver);
        assert_eq!(
            (
                why.as_str(),
                the_tokens_files_were_asked_with(&played),
                sign_ins(&played)
            ),
            (
                "shop has no client plugin: shop/client/client-plugin.wasm: 404 Not Found",
                went_with(&[OLD]),
                0
            )
        );
    }

    /// UNDER THE STOP A FILE IS TOLD AT ONCE, AND LEADS. A renewal of this
    /// process's did not help for this sign-in (the stop stands, set here
    /// as [`Driver::did_not_help`] sets it), and nobody was led yet. Shop's
    /// file is refused: nothing is signed, nothing is sent again, the
    /// person reads that the network no longer takes the sign-in, AND THE
    /// TERMINAL IS LED. And the holder's list is as long as it was: the
    /// fetch's own channel left it with the fetch. THE FAULT: a file told
    /// under the stop with nobody led; a channel nothing reads left on the
    /// list for every file refused under a stop.
    #[test]
    fn an_apps_file_refused_under_the_stop_is_told_at_once_and_leads() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-stop", false, SignIn::Gives, &takes);
        let which = driver.own_sign_in();
        driver.node.token.renewal(|_, shared| {
            shared.stops = 1;
            shared.stop = Some(Stop { which, number: 1 });
        });
        let on_the_list =
            |driver: &Driver| driver.node.token.renewal(|_, shared| shared.drivers.len());
        let before = on_the_list(&driver);
        let why = why_shop_has_no_view(&mut driver);
        assert_eq!(
            (
                why.as_str(),
                the_views_tokens(&played),
                sign_ins(&played),
                led_to(&driver),
                on_the_list(&driver)
            ),
            (
                THE_SIGN_IN_IS_NOT_TAKEN,
                went_with(&[OLD]),
                0,
                (false, false, true),
                before
            )
        );
    }

    /// A FILE GOES WITH THE TOKEN OF THE LOOK, AND ITS REFUSAL IS OF THAT
    /// TOKEN. Between the look at the holder and the request, another
    /// driver on the holder is given a token the node takes (played: the
    /// holder is written where the request is made). The request carries
    /// the token the look saw, the node refuses THAT one, and the file
    /// goes out once more with the other driver's: nothing is signed. THE
    /// FAULT: a request that carries whatever is held when it is sent,
    /// while its road is walked for the token of the look.
    #[test]
    fn an_apps_file_refused_went_with_the_token_of_the_look() {
        let takes = Takes::of(&["another-drivers"]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-of-the-look", false, SignIn::Gives, &takes);
        let holder = driver.node.token.clone();
        let fetched = driver.fetched(|apps| {
            holder.set(Some("another-drivers".to_string()));
            apps.bytes("shop", VIEW_FILE)
        });
        assert_eq!(
            (
                fetched.is_ok(),
                the_views_tokens(&played),
                sign_ins(&played)
            ),
            (true, went_with(&[OLD, "another-drivers"]), 0)
        );
    }

    /// Ten apps a home screen might list, in the order they are asked.
    const TEN: [&str; 10] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];

    /// A LIST OF APPS ENDS AT THE FIRST FILE THAT ENDS IN THE SIGN-IN. Ten
    /// candidates for a home screen's list, the session's token no longer
    /// taken, and the account's key replaced: the node refuses the
    /// sign-in. The first candidate's file is refused, ONE sign-in is
    /// tried, and the list ends there with the sentence, once: no further
    /// file is asked for and no further sign-in tried. THE FAULT: the list
    /// going on (a sign-in tried for each of the ten).
    #[test]
    fn an_apps_file_refused_ends_a_list_of_apps_at_the_first_that_ends_in_the_sign_in() {
        let takes = Takes::of(&[]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-list", false, SignIn::Refuses, &takes);
        let listed = the_list_of(&mut driver, &TEN);
        assert_eq!(
            (
                listed,
                the_views_tokens(&played).len(),
                sign_ins(&played),
                led_to(&driver)
            ),
            (
                (vec![], Some(THE_KEY_WAS_REPLACED.to_string())),
                1,
                1,
                (false, true, false)
            )
        );
    }

    /// WHAT WAS FETCHED BEFORE STAYS IN THE LIST, AND A CANDIDATE WITH NO
    /// VIEW DOES NOT END IT. Ten candidates; alice's key is locked. The
    /// node gives the first its view, fails the second for a reason of its
    /// own, gives the third its view, and refuses the fourth for the
    /// sign-in. The list has the first and the third, and ends at the
    /// fourth with the sentence. THE FAULT: the list emptied where it
    /// ends; a list ended by a file that only was not there.
    #[test]
    fn an_apps_file_refused_leaves_in_the_list_what_was_fetched_before_it() {
        let takes = Takes::of(&[]);
        takes.the_next_reads_go(&[Then::Answered, Then::Fails, Then::Answered]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-list-stays", true, SignIn::Gives, &takes);
        let listed = the_list_of(&mut driver, &TEN);
        let named = vec!["one".to_string(), "three".to_string()];
        assert_eq!(
            (listed, the_views_tokens(&played).len(), sign_ins(&played)),
            ((named, Some(THE_SIGN_IN_IS_NOT_TAKEN.to_string())), 4, 0)
        );
    }

    // -----------------------------------------------------------------
    // The trial of the key at an open, after that open's own list
    // ([`KeyTrial`])

    /// A TERMINAL OPENS, its home screen's list made, which handed it
    /// `list`: the trial of the session's key is made or not
    /// ([`Driver::check_key`]). Where it is made the test waits for its
    /// thread, so that what the node was asked is counted with no clock.
    /// Whether a trial was made.
    fn the_open_tries_the_key(driver: &mut Driver, list: KeyTrial) -> bool {
        match driver.check_key(list) {
            Some(trial) => trial.join().is_ok(),
            None => false,
        }
    }

    /// AN OPEN SIGNS IN ONCE. A terminal opens with a home screen of two
    /// apps, the session's token no longer taken and alice's key open.
    /// Shop's file is refused while the list is made; the list's fetch
    /// begins a sign-in, the node gives it a token, and shop is listed.
    /// Bank's file is then given at once, with the new token. THAT SIGN-IN
    /// IS THE TRIAL OF THE KEY, WHICHEVER FILE OF THE LIST DREW IT: the list
    /// hands "answered" to the open, which makes no trial. One sign-in at
    /// the node; the token it gave is the session's, at the holder and in
    /// the home's file under the number it had. THE FAULTS: the trial made
    /// whatever the list says (a second sign-in at the same open, and a
    /// third token); the list handing on its last file's word alone (the
    /// same, for every list but one whose last file drew the sign-in).
    #[test]
    fn an_open_whose_list_signed_in_makes_no_trial_of_the_key() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, home, played, _apart) =
            a_session_that_fetches("o-once", false, SignIn::Gives, &takes);
        let (listed, ended, list) = the_list_for_an_open(&mut driver, &["shop", "bank"]);
        let tried = the_open_tries_the_key(&mut driver, list);
        let file = Session::load(&Home(home.0.clone()));
        assert_eq!(
            (
                listed,
                ended,
                list,
                tried,
                sign_ins(&played),
                driver.node.token.get().as_deref(),
                (file.token.as_deref(), file.sign_in)
            ),
            (
                vec!["shop".to_string(), "bank".to_string()],
                None,
                KeyTrial::Answered,
                false,
                1,
                Some(FIRST_GIVEN),
                (Some(FIRST_GIVEN), Some(4))
            )
        );
    }

    /// AND ONCE WHERE THE KEY WAS REPLACED. The same open, and the node
    /// refuses the sign-in the list's fetch began: the terminals are told
    /// that the key was replaced, the list ends there with that sentence,
    /// and THE REFUSAL IS THE TRIAL'S ANSWER: the open makes none. One
    /// sign-in was tried. THE FAULT: the trial made as well: the node is
    /// asked a second time what it just refused.
    #[test]
    fn an_open_whose_lists_sign_in_was_refused_makes_no_trial_of_the_key() {
        let takes = Takes::of(&[]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("o-refused", false, SignIn::Refuses, &takes);
        let (listed, ended, list) = the_list_for_an_open(&mut driver, &["shop"]);
        let tried = the_open_tries_the_key(&mut driver, list);
        assert_eq!(
            (
                listed,
                ended,
                list,
                tried,
                sign_ins(&played),
                led_to(&driver)
            ),
            (
                vec![],
                Some(THE_KEY_WAS_REPLACED.to_string()),
                KeyTrial::Answered,
                false,
                1,
                (false, true, false)
            )
        );
    }

    /// A SIGN-IN THAT COULD NOT BE MADE IS NO ANSWER. The same open, and
    /// the node fails the sign-in the list's fetch began, for a reason of
    /// its own that says nothing of the key. The list ends there, its
    /// person reads that the network no longer takes the sign-in, and THE
    /// TRIAL IS DUE: the open makes it, as it always did (the node fails
    /// that one too: two sign-ins tried in all). THE FAULT: "could not be
    /// made" counted as the node's answer: no trial at this open.
    #[test]
    fn an_open_whose_lists_sign_in_could_not_be_made_makes_its_trial() {
        let takes = Takes::of(&[]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("o-not-made", false, SignIn::Fails, &takes);
        let (listed, ended, list) = the_list_for_an_open(&mut driver, &["shop"]);
        let tried = the_open_tries_the_key(&mut driver, list);
        assert_eq!(
            (
                listed,
                ended,
                list,
                tried,
                sign_ins(&played),
                led_to(&driver)
            ),
            (
                vec![],
                Some(THE_SIGN_IN_IS_NOT_TAKEN.to_string()),
                KeyTrial::Due,
                true,
                2,
                (false, false, false)
            )
        );
    }

    /// NOTHING REFUSED WHILE THE LIST WAS MADE: THE TRIAL AS IT ALWAYS WAS.
    /// The node takes the session's token: shop's file is there at once,
    /// the list signs nothing, and the trial is due. The open makes it:
    /// one sign-in at the node, whose token is the session's from then on.
    /// THE FAULT: the trial left out where a file was only fetched: a
    /// session whose key was replaced opens and does not say so.
    #[test]
    fn an_open_whose_list_met_no_refusal_makes_its_trial() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("o-as-ever", false, SignIn::Gives, &takes);
        let (listed, ended, list) = the_list_for_an_open(&mut driver, &["shop"]);
        let before = sign_ins(&played);
        let tried = the_open_tries_the_key(&mut driver, list);
        assert_eq!(
            (
                listed,
                ended,
                list,
                before,
                tried,
                sign_ins(&played),
                driver.node.token.get().as_deref()
            ),
            (
                vec!["shop".to_string()],
                None,
                KeyTrial::Due,
                0,
                true,
                1,
                Some(FIRST_GIVEN)
            )
        );
    }

    /// THE LOOK AT THE HOME'S SESSION IS MADE ALL THE SAME. The list's
    /// sign-in was the trial; and between the list and the open a person
    /// signs in again on the home. The open makes no trial, AND IT LOOKS:
    /// the session is found over at this turn, in the words a look always
    /// had. THE FAULT: the look left out with the sign-in: a session that
    /// is over found only at its person's next key.
    #[test]
    fn an_open_that_makes_no_trial_still_looks_at_the_homes_session() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, home, played, _apart) =
            a_session_that_fetches("o-looks", false, SignIn::Gives, &takes);
        let (_, _, list) = the_list_for_an_open(&mut driver, &["shop"]);
        the_home_says(&home, "a-persons-new", 5);
        let tried = the_open_tries_the_key(&mut driver, list);
        let said = (
            "alice signed in again on this home (in another terminal)".to_string(),
            "as alice".to_string(),
        );
        assert_eq!(
            (list, tried, sign_ins(&played), driver.session_moved()),
            (KeyTrial::Answered, false, 1, Some(said))
        );
    }

    /// A SIGN-IN THE LIST'S FETCH ONLY WAITED FOR IS NOT THE TRIAL. Another
    /// driver on the holder began a sign-in, which is being made, when
    /// shop's file is refused: the list's fetch waits for it, is given
    /// that driver's token (once it waits, which the holder's list shows),
    /// and shop is listed. Nothing here says whose key signed that
    /// sign-in: THE TRIAL IS DUE, and the open makes it. One sign-in at the
    /// node, the trial's (the other driver's is played by the test and
    /// asks the node nothing). THE FAULT: a sign-in that was only waited
    /// for counted: no trial at this open.
    #[test]
    fn an_open_whose_list_only_waited_for_a_sign_in_makes_its_trial() {
        let takes = Takes::of(&["another-drivers", GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("o-waited", false, SignIn::Gives, &takes);
        let holder = driver.node.token.clone();
        let (other, _others) = tokio::sync::mpsc::unbounded_channel();
        let begun = the_road(&holder, &other, true);
        let came_back = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ends = {
            let (holder, came_back) = (holder.clone(), came_back.clone());
            std::thread::spawn(move || loop {
                if holder.renewal(|_, shared| shared.drivers.len()) > 1 {
                    let token = Renewed::Token("another-drivers".to_string());
                    keep_and_tell(&holder, 1, token);
                    return true;
                }
                if came_back.load(Ordering::SeqCst) {
                    return false;
                }
                std::thread::yield_now();
            })
        };
        let (listed, ended, list) = the_list_for_an_open(&mut driver, &["shop"]);
        came_back.store(true, Ordering::SeqCst);
        let waited = ends.join().unwrap_or(false);
        let before = sign_ins(&played);
        let tried = the_open_tries_the_key(&mut driver, list);
        assert_eq!(
            (
                begun,
                waited,
                listed,
                ended,
                list,
                before,
                tried,
                sign_ins(&played)
            ),
            (
                Road::SignIn(1),
                true,
                vec!["shop".to_string()],
                None,
                KeyTrial::Due,
                0,
                true,
                1
            )
        );
    }

    // -----------------------------------------------------------------
    // The fuel app's plugin, asked for by the broker's loader
    // ([`crate::driver::loads`])

    /// SHOP'S PLUGIN SENDS TWO TRANSACTIONS WHILE THE FUEL APP `bank`
    /// HAS NO PLUGIN STARTED: before each is handed out the broker asks its
    /// loader for that plugin, and the loader asks the app's site. `said`:
    /// how the test's node answers the requests for that file, the loader
    /// being the driver's own on the apps' way to that node; none: the
    /// loader as the driver was made with, which names a node that is not
    /// there. After each transaction: whether the fuel app is still named,
    /// and how often the test's node was asked for a plugin file.
    fn the_fuel_app_after_two_transactions(
        name: &str,
        said: Option<&[Then]>,
    ) -> [(bool, usize); 2] {
        let takes = Takes::of(&[]);
        takes.the_next_plugin_files_go(said.unwrap_or_default());
        let (mut driver, plugin, _home, played, _apart) =
            a_session_apart(name, false, SignIn::Gives, &takes);
        if said.is_some() {
            let apps = driver.apps.clone();
            driver.broker.set_loader(crate::driver::loads(apps));
        }
        let serving = a_view_asked(&mut driver, &plugin);
        driver.broker.set_fuel_app("bank");
        [5, 6].map(|number| {
            sends(&mut driver, &plugin, serving, number);
            (
                driver.broker.fuel_app() == Some("bank"),
                count(&played.lines, FILE_LINE),
            )
        })
    }

    /// THE FUEL APP'S PLUGIN REFUSED FOR THE SIGN-IN IS NOT FETCHED NOW,
    /// not "has no plugin": the node answers its file 401, twice. After
    /// each of two transactions the fuel app is still named, and the second
    /// asked the site for the file again. THE FAULT: a fuel app dropped for
    /// as long as the process lives because its file was refused for a
    /// sign-in that a renewal mends.
    #[tokio::test]
    async fn the_fuel_apps_plugin_refused_for_the_sign_in_is_not_fetched_now_and_asked_for_again() {
        let said = [Then::Refused, Then::Refused];
        assert_eq!(
            the_fuel_app_after_two_transactions("fuel-401", Some(&said)),
            [(true, 1), (true, 2)]
        );
    }

    /// THE SAME WHERE THE NODE ANSWERS 5xx: a failure of its own says
    /// nothing of the file. THE FAULT: a fuel app dropped because the node
    /// was stopping when the first transaction came.
    #[tokio::test]
    async fn the_fuel_apps_plugin_answered_5xx_is_not_fetched_now_and_asked_for_again() {
        let said = [Then::Fails, Then::Fails];
        assert_eq!(
            the_fuel_app_after_two_transactions("fuel-5xx", Some(&said)),
            [(true, 1), (true, 2)]
        );
    }

    /// THE SAME WHERE THE NODE IS NOT REACHED: the loader names a node that
    /// is not there (the test's node is asked for no file). After each of
    /// two transactions the fuel app is still named. THE FAULT: a fuel app
    /// dropped because no connection was made once.
    #[tokio::test]
    async fn the_fuel_apps_plugin_at_a_node_not_reached_is_not_fetched_now_and_stays_named() {
        assert_eq!(
            the_fuel_app_after_two_transactions("fuel-not-reached", None),
            [(true, 0), (true, 0)]
        );
    }

    /// "NO SUCH FILE" IS THE NODE'S ANSWER ABOUT THE FILE, and stays what
    /// it was: the node answers 404. The fuel app is dropped at the first
    /// transaction, and the second asks the site for nothing. THE FAULT: a
    /// file that is not there asked for at every transaction.
    #[tokio::test]
    async fn the_fuel_apps_plugin_its_site_has_not_is_dropped_and_is_not_one_not_fetched_now() {
        assert_eq!(
            the_fuel_app_after_two_transactions("fuel-404", Some(&[])),
            [(false, 1), (false, 1)]
        );
    }

    // -----------------------------------------------------------------
    // Who bills is the chain's answer ([`crate::driver::who_bills_of`])

    /// How a service is asked a compiled query, as the node gets it; and
    /// the host `transact` is asked at, as a request names it.
    const PQL_LINE: &str = "POST /pql HTTP/1.1";
    const TRANSACT: &str = "transact.psibase.localhost";

    /// What `transact` answers in text where its row names `bank`, and
    /// where it names `other`; where it has no row, and where the row holds
    /// the account with no name; and where it refuses the field.
    const NAMES_BANK: &[u8] = br#"{"data":{"billingService":"bank"}}"#;
    const NAMES_OTHER: &[u8] = br#"{"data":{"billingService":"other"}}"#;
    const NO_ROW: &[u8] = br#"{"data":{"billingService":null}}"#;
    const NO_NAME: &[u8] = br#"{"data":{"billingService":""}}"#;
    const FIELD_REFUSED: &[u8] =
        br#"{"data":{"billingService":null},"errors":[{"message":"the row could not be read"}]}"#;

    /// `transact` answers its next read with `body`, whoever asks.
    fn transact_says(body: &'static [u8]) -> Then {
        Then::Says("200 OK", false, body)
    }

    /// The host a request named, as the node got it (with no port).
    fn the_host_of(request: &[u8]) -> String {
        String::from_utf8_lossy(request)
            .lines()
            .find_map(|line| {
                let line = line.to_ascii_lowercase();
                let host = line.strip_prefix("host: ")?;
                Some(host.split(':').next().unwrap_or_default().to_string())
            })
            .unwrap_or_default()
    }

    /// WHAT A NODE WAS ASKED OF ITS SERVICES' QUERY SIDES, in the order it
    /// came: the host and the request line of each request that asks a
    /// service how it takes a query ([`DOOR_LINE`]) or asks it one
    /// ([`READ_LINE`], [`PQL_LINE`]). (But for a signer's question to
    /// auth-sig about an account's record, which every signing asks.)
    fn the_queries(requests: &[Vec<u8>]) -> Vec<(String, String)> {
        requests
            .iter()
            .map(|request| (the_host_of(request), the_line_of(request)))
            .filter(|(_, line)| [DOOR_LINE, READ_LINE, PQL_LINE].contains(&line.as_str()))
            .filter(|(host, _)| !host.starts_with("auth-sig."))
            .collect()
    }

    /// The requests `lines`, each at `transact`'s host
    /// ([`the_queries`] tells them so).
    fn at_transact(lines: &[&str]) -> Vec<(String, String)> {
        lines
            .iter()
            .map(|line| (TRANSACT.to_string(), line.to_string()))
            .collect()
    }

    /// `transact`'s query root as far as this host asks it: who bills, as
    /// its row says (none: it has no row), or the refusal of that field.
    struct TransactsRoot(std::result::Result<Option<psibase::AccountNumber>, String>);

    #[psio::graphql_object]
    impl TransactsRoot {
        async fn billing_service(
            &self,
        ) -> std::result::Result<Option<psibase::AccountNumber>, String> {
            self.0.clone()
        }
    }

    /// How the `transact` of a test's node takes a query, and what it
    /// answers one that asks who bills.
    #[derive(Clone, Copy)]
    enum Transact {
        /// It publishes its pql schema and answers a compiled query: the
        /// account its row names (none: no row), or the field's refusal.
        Compiled(std::result::Result<Option<&'static str>, &'static str>),
        /// It publishes no schema, and answers text with this.
        Text(&'static [u8]),
        /// No node listens where this client asks.
        NotThere,
    }

    /// THE HOST'S READ OF WHO BILLS ([`crate::driver::who_bills_of`]), MADE
    /// AT A NODE THAT LISTENS ON A UNIX SOCKET in a short home of the
    /// test's own and whose `transact` is as `transact` says; every other
    /// host of that node has nothing, and neither has any other path of
    /// `transact`'s. What was read (the account's name; none: nobody bills;
    /// an error: it was not read), and what the node was asked
    /// ([`the_queries`]).
    async fn who_bills_read_at(
        name: &str,
        transact: Transact,
    ) -> (
        std::result::Result<Option<String>, ()>,
        Vec<(String, String)>,
    ) {
        use psio::graphql::service;
        let (home, proxy) = a_short_home(name);
        let play = move |line: &str, request: &[u8]| {
            let found = |body: Vec<u8>| ("200 OK", String::new(), body);
            match (transact, line) {
                _ if the_host_of(request) != TRANSACT => None,
                (Transact::Compiled(_), DOOR_LINE) => {
                    Some(service::published_schema::<TransactsRoot>().unwrap().0)
                }
                (Transact::Compiled(says), PQL_LINE) => {
                    let named = |name: &str| psibase::AccountNumber::from_exact(name).unwrap();
                    let root = TransactsRoot(
                        says.map(|name| name.map(named))
                            .map_err(|why| why.to_string()),
                    );
                    let limits = psio::graphql::Limits::default();
                    Some(service::answer(&root, &body_of(request), &limits))
                }
                (Transact::Text(body), READ_LINE) => Some(body.to_vec()),
                _ => None,
            }
            .map_or(("404 Not Found", String::new(), Vec::new()), found)
        };
        let (node, requests) = match transact {
            Transact::NotThere => (
                Node::new("http://psibase.localhost/", Some(&proxy), None, false).unwrap(),
                Default::default(),
            ),
            _ => {
                let socket = home.0.join("node");
                let (node, _lines, requests) = node_at_a_unix_socket(&socket, play, None, None);
                (node, requests)
            }
        };
        let read = crate::driver::who_bills_of(&node)
            .await
            .map(|account| account.map(|account| account.to_string()))
            .map_err(|_| ());
        let asked = the_queries(&requests.lock().unwrap());
        (read, asked)
    }

    /// WHO BILLS IS ASKED OF `transact`, AT THE DOOR IT HAS, AND NOT READ
    /// IS NO ANSWER. Where `transact` publishes its pql schema the text is
    /// compiled here and posted to its `/pql`: the account its row names
    /// is read, and no row is read as nobody. A field it refuses is not
    /// read, though the answer holds nothing in the field's place. Where
    /// it publishes no schema the text is posted to its `/graphql`. Where
    /// no node listens nothing is read. Each row: what was read, and what
    /// the node was asked, every request at `transact`'s host. THE FAULTS:
    /// another service asked (no such field there: nothing is read, and
    /// the requests name another host); an answer's errors not looked at
    /// (the refused field is read as "nobody bills").
    #[tokio::test]
    async fn who_bills_is_asked_of_transact_at_the_door_it_has_and_not_read_is_no_answer() {
        let mut found = Vec::new();
        for (name, transact) in [
            ("wb-pql", Transact::Compiled(Ok(Some("bank")))),
            ("wb-pql-no-row", Transact::Compiled(Ok(None))),
            ("wb-pql-refused", Transact::Compiled(Err("not now"))),
            ("wb-text", Transact::Text(NAMES_BANK)),
            ("wb-not-there", Transact::NotThere),
        ] {
            found.push(who_bills_read_at(name, transact).await);
        }
        let bank = || Ok(Some("bank".to_string()));
        assert_eq!(
            found,
            [
                (bank(), at_transact(&[DOOR_LINE, PQL_LINE])),
                (Ok(None), at_transact(&[DOOR_LINE, PQL_LINE])),
                (Err(()), at_transact(&[DOOR_LINE, PQL_LINE])),
                (bank(), at_transact(&[DOOR_LINE, READ_LINE])),
                (Err(()), at_transact(&[])),
            ]
        );
    }

    /// WHAT `transact`'S QUERY SERVICE PUBLISHES OF ITSELF IN THIS TREE:
    /// the schema it gives at its door (`GET /pql-schema`), and its
    /// vector for the read of who bills: for each case the text asked
    /// (`query`), what that text compiles to against the schema, as it is
    /// posted (`request`), the whole answer (`answer`) and the account
    /// named (`billing`; none: nobody). The running service's own test
    /// writes both files, and nothing of them is written out here.
    const TRANSACTS_SCHEMA: &[u8] =
        include_bytes!("../../../../packages/system/Transact/schema.bin");
    const TRANSACTS_VECTOR: &str =
        include_str!("../../../../packages/system/Transact/test/vectors/transact-pql.json");

    /// THE READ OF WHO BILLS IS POSTED AND READ AS `transact`'S OWN VECTOR
    /// HAS IT. The real read ([`crate::driver::who_bills_of`]) at a node
    /// on a unix socket whose `transact` gives the schema file at its
    /// door and answers a compiled query with the `answer` of the case at
    /// hand, whatever was posted. THE TEXT HELD is this host's own
    /// ([`crate::driver::WHO_BILLS_ASKED`]): the vector has it, character
    /// for character, with nobody named and with an account named (its
    /// other text is not this host's, and nothing is held of it). Each
    /// row, for each case of that text: its name; every body posted to
    /// `transact`'s `/pql` (the vector's `request`, byte for byte, once);
    /// and who was read to bill (the vector's `billing`). NOT HELD HERE:
    /// the text door and what is asked where
    /// ([`who_bills_is_asked_of_transact_at_the_door_it_has_and_not_read_is_no_answer`]),
    /// and that the service answers these bytes (its own test writes
    /// them). THE FAULTS: another text asked than the vector has (no case
    /// is of this host's text); one byte more posted than was compiled
    /// (the bodies are not the vector's, and who bills is read as
    /// before); an account named read as nobody; nobody named read as no
    /// answer.
    #[tokio::test]
    async fn who_bills_is_posted_and_read_as_transacts_own_vector_has_it() {
        use crate::checker::tests::{hex, unhex};
        type Row = (
            String,
            Vec<String>,
            std::result::Result<Option<String>, String>,
        );
        let asked = crate::driver::WHO_BILLS_ASKED;
        let vector: serde_json::Value = serde_json::from_str(TRANSACTS_VECTOR).unwrap();
        let cases = vector["cases"].as_array().unwrap();
        let said = |case: &serde_json::Value, member: &str| {
            case[member].as_str().unwrap_or_default().to_string()
        };
        let held: Vec<&serde_json::Value> = cases
            .iter()
            .filter(|case| case["query"].as_str() == Some(asked))
            .collect();
        let texts: Vec<String> = cases.iter().map(|case| said(case, "query")).collect();
        assert!(
            held.iter().any(|case| case["billing"].is_null())
                && held.iter().any(|case| case["billing"].is_string()),
            "transact's vector does not have this host's text {asked:?} both with nobody \
             named and with an account named: its texts are {texts:?}"
        );
        let mut found: Vec<Row> = Vec::new();
        let mut the_vector_has: Vec<Row> = Vec::new();
        for (at, case) in held.iter().enumerate() {
            let answer = unhex(&said(case, "answer"));
            let (home, _proxy) = a_short_home(&format!("wb-vector-{at}"));
            let play = move |line: &str, request: &[u8]| match line {
                _ if the_host_of(request) != TRANSACT => {
                    ("404 Not Found", String::new(), Vec::new())
                }
                DOOR_LINE => ("200 OK", String::new(), TRANSACTS_SCHEMA.to_vec()),
                PQL_LINE => ("200 OK", String::new(), answer.clone()),
                _ => ("404 Not Found", String::new(), Vec::new()),
            };
            let socket = home.0.join("node");
            let (node, _lines, requests) = node_at_a_unix_socket(&socket, play, None, None);
            let read = crate::driver::who_bills_of(&node)
                .await
                .map(|account| account.map(|account| account.to_string()))
                .map_err(|why| format!("{why:#}"));
            let posted = requests
                .lock()
                .unwrap()
                .iter()
                .filter(|request| the_host_of(request) == TRANSACT)
                .filter(|request| the_line_of(request) == PQL_LINE)
                .map(|request| hex(&body_of(request)))
                .collect();
            found.push((said(case, "name"), posted, read));
            the_vector_has.push((
                said(case, "name"),
                vec![said(case, "request")],
                Ok(case["billing"].as_str().map(str::to_string)),
            ));
        }
        assert_eq!(
            found, the_vector_has,
            "each row: the vector's case; every body posted to transact's /pql (its \
             `request`); who was read to bill (its `billing`)"
        );
    }

    /// ONLY THE FIELD ITSELF SAYS THAT NOBODY BILLS
    /// ([`crate::driver::who_bills_in`]): answered as nothing, or as the
    /// empty name. An account's name is that account. Everything else is
    /// not read: errors with no data, errors beside the field, data
    /// without the field, a value that is no text, text that is no
    /// account's name, and bytes that are no answer. THE FAULTS: an
    /// answer's errors not looked at; what does not say who bills, or
    /// names no account, read as "nobody bills".
    #[test]
    fn only_the_field_itself_says_that_nobody_bills() {
        let answers: [&[u8]; 9] = [
            NAMES_BANK,
            NO_ROW,
            NO_NAME,
            FIELD_REFUSED,
            br#"{"errors":[{"message":"no such field"}]}"#,
            br#"{"data":{}}"#,
            br#"{"data":{"billingService":7}}"#,
            br#"{"data":{"billingService":"Not An Account"}}"#,
            b"the node is stopping",
        ];
        let read = answers.map(|answer| {
            crate::driver::who_bills_in(answer)
                .map(|account| account.map(|account| account.to_string()))
                .map_err(|_| ())
        });
        let not_read = Err(());
        assert_eq!(
            read,
            [
                Ok(Some("bank".to_string())),
                Ok(None),
                Ok(None),
                not_read.clone(),
                not_read.clone(),
                not_read.clone(),
                not_read.clone(),
                not_read.clone(),
                not_read
            ]
        );
    }

    /// WHAT BECAME OF ONE TRANSACTION ([`Billed::sends`]): the apps whose
    /// plugin was asked to keep the payer's fuel up for it (`top_up`), each
    /// with HOW MANY TRANSACTIONS THE NODE HAD BEEN PUSHED WHEN IT WAS
    /// ASKED (as many as were applied before this one: it is asked before
    /// this one is signed); and the block of the receipt shop's plugin was
    /// answered with, or what it was told instead.
    type Sent = (
        Vec<(&'static str, usize)>,
        std::result::Result<Option<u32>, String>,
    );

    /// A transaction for which no plugin was asked for fuel, applied.
    fn unasked() -> Sent {
        (Vec::new(), Ok(Some(70)))
    }

    /// WHAT A CASE OF WHO BILLS HAS: alice's session at a node that listens
    /// on a unix socket in a short home of the test's own and takes her
    /// token ([`such_a_node`]: her transactions are applied, in block 70);
    /// shop's plugin, whose view is open and has asked it something
    /// (`serving`); and the plugins of `bank` and of `other`, with how
    /// many `top_up`s of each were answered. NO FUEL APP IS NAMED: who
    /// bills is the chain's to say, as the driver was made. `held`: the
    /// reads the node holds back, kept so that each stays unanswered.
    struct Billed {
        driver: Driver,
        shop: Fake,
        serving: u64,
        fuel: [(&'static str, Fake, usize); 2],
        played: Played,
        held: Vec<HeldBack>,
        _homes: (OwnHome, OwnHome),
    }

    impl Billed {
        /// `said`: what the node does with the next reads it gets, in the
        /// order it gets them ([`Takes::the_next_reads_go`]). The only
        /// reads of these cases are the host's of who bills, at
        /// `transact`, which publishes no schema at this node.
        async fn at(name: &str, said: &[Then]) -> Billed {
            let takes = Takes::of(&[OLD]);
            takes.the_next_reads_go(said);
            let (home, _) = a_short_home(name);
            let (mut driver, shop, the_same_home) =
                a_driver_at(home.0.clone(), false, "alice", "shop");
            alice_can_sign(&mut driver, &home);
            let record = the_users_record(&driver);
            let socket = home.0.join("node");
            let (mut node, played) =
                such_a_node(Some(socket.as_path()), record, SignIn::Gives, takes).await;
            node.token = driver.node.token.clone();
            node.token.set(Some(OLD.to_string()));
            driver.node = node;
            the_home_says(&home, OLD, 4);
            driver.note_session();
            let fuel = ["bank", "other"].map(|app| {
                let plugin = Fake::default();
                assert!(driver.broker.add_plugin(app, Box::new(plugin.clone())));
                (app, plugin, 0)
            });
            let view = Fake::default();
            driver.open_view(0, "shop", Box::new(view.clone()));
            driver.settle();
            driver.told_of = 70;
            let serving = the_view_asks(&mut driver, &shop, &view, 0);
            Billed {
                driver,
                shop,
                serving,
                fuel,
                played,
                held: Vec::new(),
                _homes: (home, the_same_home),
            }
        }

        /// SHOP'S PLUGIN SENDS ONE TRANSACTION of one action of its own, as
        /// its request `number`, AND THE DRIVER RUNS UNTIL THE PLUGIN HAS
        /// ITS ANSWER. A plugin that is asked to keep the payer's fuel up
        /// says yes and adds nothing. A read the node holds back stays
        /// held, and the time the broker gives the host's word
        /// (`FUEL_TIMEOUT_MS`) is let pass on the driver's clock; a
        /// transaction that has not reached the key forty turns after that
        /// is "not handed on". What became of it ([`Sent`]).
        async fn sends(&mut self, number: u64) -> Sent {
            use psibase_client_plugin::envelope::{Envelope, OK};
            sends(&mut self.driver, &self.shop, self.serving, number);
            let mut asked = Vec::new();
            let end = Instant::now() + Duration::from_secs(60);
            let (at_the_key, mut turns) = (self.driver.heads_asked, None::<u32>);
            while self.shop.replies(number).is_empty() && Instant::now() < end {
                for (app, plugin, answered) in self.fuel.iter_mut() {
                    let top_ups: Vec<u64> = plugin
                        .got()
                        .iter()
                        .filter(|e| {
                            e.in_reply_to.is_none() && e.method == psibase_broker::broker::TOP_UP
                        })
                        .map(|e| e.request)
                        .collect();
                    if let Some(top_up) = top_ups.get(*answered) {
                        *answered += 1;
                        asked.push((*app, pushes(&self.played.lines)));
                        plugin.will_say(Envelope {
                            instance: plugin.instance(),
                            in_reply_to: Some(*top_up),
                            method: OK.to_string(),
                            ..Envelope::default()
                        });
                        self.driver.broker.notify(app, "poke", vec![]);
                    }
                }
                if let Ok(held) = self.played.held.try_recv() {
                    self.held.push(held);
                    self.driver.ahead_ms += psibase_broker::broker::FUEL_TIMEOUT_MS + 1;
                    turns = Some(40);
                }
                match turns {
                    Some(0) if self.driver.heads_asked == at_the_key => {
                        return (asked, Err("not handed on".to_string()));
                    }
                    Some(left) => turns = Some(left.saturating_sub(1)),
                    None => {}
                }
                self.driver.step(Duration::from_millis(50)).await;
            }
            (asked, the_block_of(the_answer(&self.shop, number)))
        }

        /// What the node was asked of its services' query sides so far
        /// ([`the_queries`]).
        fn asked(&self) -> Vec<(String, String)> {
            the_queries(&self.played.requests.lock().unwrap())
        }
    }

    /// THE ACCOUNT THE CHAIN NAMES IS ASKED FOR FUEL BEFORE EACH
    /// TRANSACTION IS SIGNED, AND THE CHAIN IS ASKED ONCE. `transact`
    /// names `bank`. Shop's plugin sends a transaction: `bank`'s plugin is
    /// asked to keep the payer's fuel up while the node has been pushed
    /// nothing, and then the transaction is applied. MEANWHILE THE CHAIN'S
    /// ANSWER CHANGES (a read now would name `other`). The second
    /// transaction asks `bank`'s plugin again, before it is signed, and
    /// `other`'s is asked nothing: what the chain said first is kept by
    /// the broker for its life, and the chain is not asked again. The node
    /// was asked who bills once in all: how `transact` takes a query, and
    /// the query. THE FAULTS: the host not said to answer who bills
    /// (nobody is asked for fuel, and the chain is asked nothing); the
    /// account the chain names told to the broker as nobody; the chain
    /// asked again at each transaction that is handed out.
    #[tokio::test]
    async fn the_account_the_chain_names_is_asked_for_fuel_before_each_transaction_and_the_chain_once(
    ) {
        let said = [transact_says(NAMES_BANK), transact_says(NAMES_OTHER)];
        let mut billed = Billed::at("wb-named", &said).await;
        let sent = [billed.sends(60).await, billed.sends(61).await];
        assert_eq!(
            (sent, billed.asked()),
            (
                [
                    (vec![("bank", 0)], Ok(Some(70))),
                    (vec![("bank", 1)], Ok(Some(70)))
                ],
                at_transact(&[DOOR_LINE, READ_LINE])
            )
        );
    }

    /// WHERE THE CHAIN NAMES NOBODY, NOBODY IS ASKED FOR FUEL, AND THE
    /// CHAIN IS NOT ASKED AGAIN. `transact` has no row; and, in a session
    /// of its own, a row with the account that has no name. The
    /// transaction is applied and no plugin was asked to keep fuel up.
    /// MEANWHILE THE CHAIN COMES TO NAME `bank`. The second transaction is
    /// applied as the first was, and the node was asked who bills once in
    /// all: "nobody" is an answer, which the broker keeps for its life, so
    /// a session that stays open asks no plugin for fuel until it is
    /// started again. THE FAULT: "nobody" told to the broker as not said
    /// (the second transaction asks the chain again, and `bank`'s plugin).
    #[tokio::test]
    async fn where_the_chain_names_nobody_nobody_is_asked_for_fuel_and_the_chain_is_not_asked_again(
    ) {
        let mut found = Vec::new();
        for (name, nobody) in [("wb-no-row", NO_ROW), ("wb-no-name", NO_NAME)] {
            let said = [transact_says(nobody), transact_says(NAMES_BANK)];
            let mut billed = Billed::at(name, &said).await;
            let sent = [billed.sends(60).await, billed.sends(61).await];
            found.push((sent, billed.asked()));
        }
        let each = || ([unasked(), unasked()], at_transact(&[DOOR_LINE, READ_LINE]));
        assert_eq!(found, [each(), each()]);
    }

    /// WHERE WHO BILLS IS NOT READ, THE TRANSACTION GOES ON WITH NOBODY
    /// ASKED FOR FUEL, AND THE NEXT TRANSACTION ASKS THE CHAIN AGAIN. Four
    /// ways it is not read, each in a session of its own and twice in a
    /// row: the node fails (503); the node refuses the read for the
    /// sign-in (401, with its sign); `transact` refuses the field; and the
    /// node says nothing at all, for longer than the broker gives the
    /// host's word. Each of the two transactions is applied, and no plugin
    /// was asked to keep fuel up. THEN THE CHAIN IS READ, and names
    /// `bank`: the third transaction asks `bank`'s plugin before it is
    /// signed. The node was asked who bills at each of the three. THE
    /// FAULTS: what was not read told to the broker as "nobody bills"
    /// (kept for its life: the third transaction asks no plugin, and the
    /// chain is asked once); an answer's errors not looked at (the same
    /// for the refused field); the broker not told the time (the
    /// transaction whose read the node holds back is not handed on).
    #[tokio::test]
    async fn where_who_bills_is_not_read_the_transaction_goes_on_unasked_and_the_next_asks_again() {
        let mut found = Vec::new();
        for (name, not_read) in [
            ("wb-503", Then::Fails),
            ("wb-401", Then::Refused),
            ("wb-field", transact_says(FIELD_REFUSED)),
            ("wb-held", Then::Held),
        ] {
            let said = [not_read, not_read, transact_says(NAMES_BANK)];
            let mut billed = Billed::at(name, &said).await;
            let sent = [
                billed.sends(60).await,
                billed.sends(61).await,
                billed.sends(62).await,
            ];
            found.push((sent, billed.asked()));
        }
        let each = || {
            (
                [unasked(), unasked(), (vec![("bank", 2)], Ok(Some(70)))],
                at_transact(&[DOOR_LINE, READ_LINE, READ_LINE, READ_LINE]),
            )
        };
        assert_eq!(found, [each(), each(), each(), each()]);
    }

    // -----------------------------------------------------------------
    // ONLY THE NODE'S SIGN IS THE SIGN-IN'S, on whatever status
    // (gofractally/psibase#3440). A status is a service's to write.

    /// What shop says of its own where it refuses a read; and what a node
    /// that serves everybody answers a read it serves as nobody's.
    const NOT_YOURS: &[u8] = b"not yours";
    const MEMBERS_ONLY: &[u8] = b"members only";
    const NOBODYS: &[u8] = br#"{"data":{"thread":null}}"#;
    /// What a plugin is told of each of shop's own refusals.
    const SHOPS_403: &str = "refused: the node refused the query (403): not yours";
    const SHOPS_401: &str = "refused: the node refused the query (401): members only";
    /// What a plugin is told of a read its service answered with a
    /// redirect, after the kind `host` and the address that was asked: the
    /// node client's own words, which name the host that answered and not
    /// where it leads.
    const NOT_FOLLOWED: &str = "shop.psibase.localhost redirected: a redirect is not followed";

    /// A SERVICE'S OWN 403 AND 401 ARE ITS WORD ABOUT THAT READ, AND
    /// NOTHING OF THE SIGN-IN'S. Alice's key is open, and the node takes
    /// her session's token. Shop answers one read 403 and the next 401, in
    /// words of its own and WITHOUT THE NODE'S SIGN. Each plugin call is
    /// told the refusal of that read, with its status and shop's words;
    /// nothing is signed; no terminal is led anywhere; the token held is
    /// the one it was, and the next read goes out with it and is answered.
    /// THEN THE NODE'S OWN WORD: the read after that is answered 401 WITH
    /// the sign, and is renewed for, once, and answered. THE FAULT: a
    /// status read as the sign-in's: the person's key signs a sign-in for
    /// a service's refusal, and the refusal after it ends in the stop and
    /// the sign-in screen.
    #[tokio::test]
    async fn a_services_own_403_and_401_are_that_reads_refusal_and_nothing_is_signed() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("own-refusal", false, SignIn::Gives, &takes, true).await;
        takes.the_next_reads_go(&[
            Then::Says("403 Forbidden", false, NOT_YOURS),
            Then::Says("401 Unauthorized", false, MEMBERS_ONLY),
            Then::Answered,
            Then::Refused,
        ]);
        let mut found = Vec::new();
        for number in 1..=4 {
            reads(&mut driver, &plugin, number, "query");
            let told = answered_within(&mut driver, &plugin, number, &played.lines, (1, 5)).await;
            found.push((
                told,
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                driver.node.token.get(),
            ));
        }
        let (answer, nobody_led) = (Ok(psio::to_pssz(&ANSWER.to_vec())), (false, false, false));
        let (old, renewed) = (Some(OLD.to_string()), Some(FIRST_GIVEN.to_string()));
        assert_eq!(
            (found, the_tokens_reads_went_with(&played)),
            (
                vec![
                    (Err(SHOPS_403.to_string()), 0, nobody_led, old.clone()),
                    (Err(SHOPS_401.to_string()), 0, nobody_led, old.clone()),
                    (answer.clone(), 0, nobody_led, old),
                    (answer, 1, nobody_led, renewed)
                ],
                went_with(&[OLD, OLD, OLD, OLD, FIRST_GIVEN])
            )
        );
    }

    /// THE SAME WITH THE KEY LOCKED: NO SIGN-IN SCREEN AT A SERVICE'S OWN
    /// REFUSAL. Shop answers one read 403 and the next 401 without the
    /// node's sign. Each plugin call is told that read's refusal; no
    /// terminal is told that the sign-in is not taken; the key is still
    /// locked; the node was asked nothing a signing begins with; and the
    /// read after them goes out with the session's token and is answered.
    /// THE FAULT: a person put before the sign-in screen, and a plugin
    /// told `not-signed-in`, because an app's service refused a read.
    #[tokio::test]
    async fn with_a_locked_key_a_services_own_refusal_leads_nobody_to_the_sign_in() {
        let takes = Takes::of(&[OLD]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("own-refusal-locked", true, SignIn::Gives, &takes, true).await;
        takes.the_next_reads_go(&[
            Then::Says("403 Forbidden", false, NOT_YOURS),
            Then::Says("401 Unauthorized", false, MEMBERS_ONLY),
            Then::Answered,
        ]);
        let mut found = Vec::new();
        for number in 1..=3 {
            reads(&mut driver, &plugin, number, "query");
            let told = answered(&mut driver, &plugin, number).await;
            found.push((told, led_to(&driver)));
        }
        let nobody_led = (false, false, false);
        assert_eq!(
            (
                found,
                driver.vault.is_unlocked("alice"),
                count(&played.lines, HEAD_LINE),
                count(&played.lines, LOGIN_LINE),
                the_tokens_reads_went_with(&played)
            ),
            (
                vec![
                    (Err(SHOPS_403.to_string()), nobody_led),
                    (Err(SHOPS_401.to_string()), nobody_led),
                    (Ok(psio::to_pssz(&ANSWER.to_vec())), nobody_led)
                ],
                false,
                0,
                0,
                went_with(&[OLD, OLD, OLD])
            )
        );
    }

    /// The statuses a node may write its sign on beside 401, each with
    /// what the answer carries: a 403, and the 200 of a node that serves
    /// everybody, whose body is nobody's answer.
    const SIGNED: [(&str, &str, &[u8]); 2] = [
        ("403", "403 Forbidden", b"sign-in required"),
        ("200", "200 OK", NOBODYS),
    ];

    /// THE SIGN IS THE SIGN-IN'S ON WHATEVER STATUS. The node no longer
    /// takes the session's token and says so with its sign: on a 403, and
    /// on the 200 of a node that serves everybody, which answered the read
    /// as nobody's. Alice's key is open. Either way the host signs in
    /// again, once, sends the read again with the token given, and THE
    /// PLUGIN HAS THE ANSWER MADE FOR ALICE: what came with the sign was
    /// made for nobody and is not handed on. THE FAULT: the sign read on a
    /// 401 alone; nobody's answer handed to the plugin as alice's, with no
    /// word that her sign-in ended.
    #[tokio::test]
    async fn the_sign_on_a_403_and_on_a_200_is_renewed_for_and_nobodys_answer_is_not_handed_on() {
        let mut found = Vec::new();
        for (name, status, body) in SIGNED {
            let takes = Takes::of(&[GIVEN]);
            let (mut driver, plugin, _home, played) = a_session_at_its_node(
                &format!("signed-{name}"),
                false,
                SignIn::Gives,
                &takes,
                true,
            )
            .await;
            takes.the_next_reads_go(&[Then::Says(status, true, body)]);
            reads(&mut driver, &plugin, 1, "query");
            let told = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
            found.push((
                name,
                told,
                count(&played.lines, LOGIN_LINE),
                the_tokens_reads_went_with(&played),
                led_to(&driver),
            ));
        }
        let renewed = |name| {
            (
                name,
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                1,
                went_with(&[OLD, FIRST_GIVEN]),
                (false, false, false),
            )
        };
        assert_eq!(found, [renewed("403"), renewed("200")]);
    }

    /// THE SAME WITH THE KEY LOCKED: the sign on a 403 and on a 200 ends
    /// in the sign-in, as on a 401. The plugin is told that the network no
    /// longer takes the sign-in, AND NOT NOBODY'S ANSWER; the terminal is
    /// told so (which brings up its sign-in screen); the key is still
    /// locked; nothing is signed and the read went out once. THE FAULT: a
    /// person whose sign-in ended left reading nobody's answers under a
    /// bar that says she is signed in.
    #[tokio::test]
    async fn with_a_locked_key_the_sign_on_a_403_and_on_a_200_leads_to_the_sign_in() {
        let mut found = Vec::new();
        for (name, status, body) in SIGNED {
            let takes = Takes::of(&[GIVEN]);
            let (mut driver, plugin, _home, played) = a_session_at_its_node(
                &format!("signed-locked-{name}"),
                true,
                SignIn::Gives,
                &takes,
                true,
            )
            .await;
            takes.the_next_reads_go(&[Then::Says(status, true, body)]);
            reads(&mut driver, &plugin, 1, "query");
            let told = answered(&mut driver, &plugin, 1).await;
            found.push((
                name,
                told,
                led_to(&driver),
                driver.vault.is_unlocked("alice"),
                count(&played.lines, LOGIN_LINE),
                count(&played.lines, READ_LINE),
            ));
        }
        let ended = |name| {
            (
                name,
                Err(NOT_TAKEN.to_string()),
                (false, false, true),
                false,
                0,
                1,
            )
        };
        assert_eq!(found, [ended("403"), ended("200")]);
    }

    /// A READ ITS SERVICE SENDS ON TO A HOST OUTSIDE THE NETWORK ENDS AT
    /// THE REDIRECT, AND NOTHING IS SIGNED. Shop answers its plugin's read
    /// 307, to a host outside the network that answers whatever reaches
    /// it 401 and writes the sign's words itself. This client follows no
    /// redirect (gofractally/psibase#3457): THE HOST OUTSIDE IS NOT
    /// ASKED. The plugin is told that the read ended at the redirect, AS
    /// A FAILURE OF THE KIND `host` (the request itself came to nothing:
    /// no answer of its service was read): the address that was asked
    /// and the host that answered, and not where it leads. Nothing is
    /// signed; nobody is led; the read went out once; the token held is
    /// the one it was. THE FAULT: the client made with no word on
    /// redirects: the read is posted again where shop's `Location` says,
    /// and what the host outside answers there is told to the plugin as
    /// its own service's refusal. AND: the node client's sentence handed
    /// on with no kind, which a plugin takes for its own module's failure.
    #[tokio::test]
    async fn a_read_sent_on_to_a_host_outside_ends_at_the_redirect_and_nothing_is_signed() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("sign-elsewhere", false, SignIn::Gives, &takes, true).await;
        let port = driver.node.api.port().expect("a test's node has a port");
        takes.the_next_reads_go(&[Then::Elsewhere]);
        reads(&mut driver, &plugin, 1, "query");
        let told = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        assert_eq!(
            (
                told,
                count(&played.lines, ELSEWHERE_LINE),
                count(&played.lines, LOGIN_LINE),
                count(&played.lines, READ_LINE),
                driver.node.token.get().as_deref(),
                led_to(&driver)
            ),
            (
                Err(format!(
                    "host: error following redirect for url (http://shop.psibase.localhost:{port}/graphql): {NOT_FOLLOWED}"
                )),
                0,
                0,
                1,
                Some(OLD),
                (false, false, false)
            )
        );
    }

    /// A REFUSAL'S HEAD WHOSE BODY CANNOT BE READ IS THE REQUEST'S FAILURE,
    /// AND NOTHING IS SIGNED. The node answers shop's read with a
    /// refusal's head: a 401 WITH ITS SIGN that the token was passed over,
    /// and (another session) a 500. Each time it says that the body is
    /// packed (`Content-Encoding: gzip`) and sends bytes that are no gzip
    /// stream. The head's word does not win: the plugin is told a failure
    /// OF THE KIND `host`, and after the kind the node client's own
    /// sentence, whole; not that the sign-in is no longer taken, and not a
    /// refusal with the status. Alice's key is open and the node would
    /// give a sign-in: nothing is signed, the read went out once, the
    /// token held is the one it was, and nobody is led anywhere. THE
    /// FAULT: the head read alone: a sign-in made for an answer that could
    /// not be read, and the read sent again; a refusal told in words no
    /// answer gave.
    #[tokio::test]
    async fn a_refusals_head_whose_body_cannot_be_read_is_the_requests_failure() {
        let (mut found, mut wanted) = (Vec::new(), Vec::new());
        for (name, status, sign) in [
            ("401-sign", "401 Unauthorized", true),
            ("500", "500 Internal Server Error", false),
        ] {
            let takes = Takes::of(&[OLD, GIVEN]);
            let (mut driver, plugin, _home, played) = a_session_at_its_node(
                &format!("head-unread-{name}"),
                false,
                SignIn::Gives,
                &takes,
                true,
            )
            .await;
            // (Two reads so: the plugin's, and the one below that has the
            // node client's sentence for such an answer.)
            takes.the_next_reads_go(&[Then::Unreadable(status, sign); 2]);
            reads(&mut driver, &plugin, 1, "query");
            let told = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
            let then = (
                count(&played.lines, LOGIN_LINE),
                count(&played.lines, READ_LINE),
                driver.node.token.get(),
                led_to(&driver),
            );
            let query = a_query();
            let sentence = match driver
                .node
                .read("shop", &query.content_type, query.body)
                .await
            {
                Ok(_) => "the node answered".to_string(),
                Err(error) => format!("{error:#}"),
            };
            found.push((name, told, then));
            wanted.push((
                name,
                Err(format!("host: {sentence}")),
                (0, 1, Some(OLD.to_string()), (false, false, false)),
            ));
        }
        assert_eq!(found, wanted);
    }

    /// AN APP'S FILE ITS SITE REFUSES OF ITS OWN IS THE SITE'S ANSWER, AND
    /// NOTHING OF THE SIGN-IN'S. The node takes the session's token, and
    /// shop's site answers its view file 403 without the node's sign. The
    /// person reads the site's own answer; nothing is signed; nobody is
    /// led; and the file asked for after it goes out with the token held
    /// and is there. THE FAULT: a sign-in signed for a file its site keeps
    /// from this person, and the file fetched "once more" for it.
    #[test]
    fn an_apps_file_its_site_refuses_of_its_own_is_the_sites_answer_and_nothing_is_signed() {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-own-403", false, SignIn::Gives, &takes);
        takes.the_next_reads_go(&[Then::Says("403 Forbidden", false, NOT_YOURS)]);
        let why = why_shop_has_no_view(&mut driver);
        let after = shop_has_a_view(&mut driver);
        assert_eq!(
            (
                why.as_str(),
                after,
                the_views_tokens(&played),
                sign_ins(&played),
                led_to(&driver)
            ),
            (
                "shop has no terminal view: shop/cli/cli.wasm: 403 Forbidden",
                true,
                went_with(&[OLD, OLD]),
                0,
                (false, false, false)
            )
        );
    }

    /// AN APP'S FILE THAT COMES WITH THE SIGN IS NOT TAKEN AS IT CAME: the
    /// site serves everybody and gave the file to a request whose token
    /// the node passed over (200, with the sign). Alice's key is open: the
    /// host signs in again, once, and the file is asked for once more with
    /// the token given. And with the key locked: the person reads that the
    /// network no longer takes the sign-in, the terminal is led, and
    /// nothing is signed. THE FAULT: the sign read only where the status
    /// is a refusal: a session whose sign-in ended goes on as nobody and
    /// is told nothing.
    #[test]
    fn an_apps_file_that_comes_with_the_sign_is_asked_for_again_after_one_sign_in() {
        let mut found = Vec::new();
        for (name, locked) in [("f-signed-200", false), ("f-signed-200-locked", true)] {
            let takes = Takes::of(&[GIVEN]);
            let (mut driver, _home, played, _apart) =
                a_session_that_fetches(name, locked, SignIn::Gives, &takes);
            takes.the_next_reads_go(&[Then::Says("200 OK", true, A_MODULE)]);
            // (As a list of apps asks for it: nothing is started.)
            let has = match driver.has("shop", VIEW_FILE) {
                Ok(true) => "it is there".to_string(),
                Ok(false) => "it is not there".to_string(),
                Err(ended) => format!("{ended:#}"),
            };
            found.push((
                locked,
                has,
                the_views_tokens(&played),
                sign_ins(&played),
                led_to(&driver),
            ));
        }
        assert_eq!(
            found,
            [
                (
                    false,
                    "it is there".to_string(),
                    went_with(&[OLD, FIRST_GIVEN]),
                    1,
                    (false, false, false)
                ),
                (
                    true,
                    THE_SIGN_IN_IS_NOT_TAKEN.to_string(),
                    went_with(&[OLD]),
                    0,
                    (false, false, true)
                )
            ]
        );
    }

    /// THE FUEL APP'S PLUGIN ITS SITE REFUSES OF ITS OWN GOES THE ROAD A
    /// 5xx GOES: it is not "no such file". The node answers the file 403
    /// without its sign, twice; or 401 so; and, beside them, 503 twice.
    /// Each way the fuel app is still named after each of two
    /// transactions, and the second asked the site for the file again:
    /// what could not be asked is not "there is none". THE FAULT: a fuel
    /// app dropped for as long as the process lives because its site
    /// refused the file once.
    #[tokio::test]
    async fn the_fuel_apps_plugin_its_site_refuses_of_its_own_goes_the_road_of_a_5xx() {
        let ways = [
            (
                "fuel-own-403",
                [Then::Says("403 Forbidden", false, NOT_YOURS); 2],
            ),
            (
                "fuel-own-401",
                [Then::Says("401 Unauthorized", false, MEMBERS_ONLY); 2],
            ),
            ("fuel-503", [Then::Fails; 2]),
        ];
        let found =
            ways.map(|(name, said)| (name, the_fuel_app_after_two_transactions(name, Some(&said))));
        let not_now = |name| (name, [(true, 1), (true, 2)]);
        assert_eq!(
            found,
            [
                not_now("fuel-own-403"),
                not_now("fuel-own-401"),
                not_now("fuel-503")
            ]
        );
    }

    /// WHERE NOBODY IS SIGNED IN, WHAT THE NODE ANSWERED AS NOBODY'S IS
    /// THE ASKER'S. A guest's session holds a guest's token the node has
    /// passed over; the node serves everybody, and answers the read 200
    /// WITH ITS SIGN. The plugin has that answer: it was made for nobody,
    /// and the asker is nobody. The read went out once, with the guest's
    /// token, and no guest's token was asked for. THE FAULT: a guest kept
    /// from every answer of a node that serves everybody, and told that
    /// the network no longer takes "this sign-in", once the guest's token
    /// is passed over.
    #[tokio::test]
    async fn a_guests_read_the_node_answered_as_nobodys_with_its_sign_is_handed_on() {
        let takes = Takes::of(&[GUEST_GIVEN]);
        let (mut driver, plugin, _home, played, _node) =
            a_guests_session("g-read-200-sign", SignIn::Gives, &takes).await;
        takes.the_next_reads_go(&[Then::Says("200 OK", true, NOBODYS)]);
        reads(&mut driver, &plugin, 1, "query");
        let read = answered_within(&mut driver, &plugin, 1, &played.lines, (0, 2)).await;
        assert_eq!(
            (
                read,
                count(&played.lines, GUEST_LINE),
                the_tokens_reads_went_with(&played)
            ),
            (
                Ok(psio::to_pssz(&NOBODYS.to_vec())),
                0,
                went_with(&[A_GUESTS])
            )
        );
    }

    /// AND SO IS AN APP'S FILE. Shop's site serves everybody, and gives
    /// its view file to a guest whose token the node passed over (200,
    /// with the sign). The file is the guest's: it is there, it went out
    /// once, and no guest's token and no sign-in is asked for. THE FAULT:
    /// an app a guest cannot open at a node that serves everybody, for a
    /// sign-in nobody made.
    #[test]
    fn an_apps_file_that_comes_with_the_sign_where_nobody_is_signed_in_is_the_askers() {
        let dir = std::env::temp_dir().join(format!(
            "psicl-driver-test-{}-renewal-f-guest-200-sign",
            std::process::id()
        ));
        let (mut driver, _plugin, _home) = a_driver_at(dir, false, "", "shop");
        let takes = Takes::of(&[GUEST_GIVEN]);
        takes.the_next_reads_go(&[Then::Says("200 OK", true, A_MODULE)]);
        let (mut node, played, _apart) = a_node_apart(Vec::new(), SignIn::Gives, takes);
        node.token = driver.node.token.clone();
        node.token.set(Some(A_GUESTS.to_string()));
        driver.node = node;
        apps_reach_the_node(&mut driver);
        // (As a list of apps asks for it: nothing is started.)
        let has = match driver.has("shop", VIEW_FILE) {
            Ok(true) => "it is there",
            Ok(false) => "it is not there",
            Err(_) => "the road ended in the sign-in",
        };
        assert_eq!(
            (
                has,
                the_views_tokens(&played),
                count(&played.lines, GUEST_LINE),
                sign_ins(&played)
            ),
            ("it is there", went_with(&[A_GUESTS]), 0, 0)
        );
    }

    // -----------------------------------------------------------------
    // THE HOST'S OWN READ OF WHAT ACCOUNTS ARE CALLED (`account_of`,
    // `account_names`) GOES THE ROAD OF A PLUGIN'S READ
    // (gofractally/psibase#3499). It is made for a plugin, with the
    // person's token: an answer that says the sign-in is not taken is
    // renewed for and the call made again, and whatever else comes of it
    // is told in a read's words.

    /// A name a person types, too long to be read back from its number;
    /// what the Accounts service answers the host's question for that one
    /// number where a row is stored under the spelling; and its words
    /// where it fails of its own.
    const A_NAME: &str = "a-very-long-account-name";
    const NAMED: &[u8] = br#"{"data":{"accountNames":["a-very-long-account-name"]}}"#;
    const AWAY: &[u8] = b"the service is away";

    /// The number of [`A_NAME`].
    fn the_number() -> u64 {
        psibase_client_plugin::names::typed_number(A_NAME).unwrap()
    }

    /// Shop's plugin asks the host which account a person means by
    /// [`A_NAME`] (`account_of`), as its request `number`.
    fn asks_which_account(driver: &mut Driver, plugin: &Fake, number: u64) {
        let typed = (A_NAME.to_string(),);
        asks_host(driver, plugin, "shop", None, number, "account_of", &typed)
    }

    /// What `account_of` answers where the account is stored under the
    /// spelling: its number.
    fn the_account() -> std::result::Result<Vec<u8>, String> {
        Ok(psio::to_pssz(&Some(the_number())))
    }

    /// THE KEY WAS REPLACED, AND THE FIRST THING A PERSON TRIES SAYS SO. A
    /// plugin asks which account a typed name is before it sends anything.
    /// The node no longer takes the session's token and answers the host's
    /// read of the names 401, with its sign; alice's key is open, and the
    /// node refuses the sign-in made with it ("Login failed"). The plugin
    /// is told that the key was replaced; the terminal is told so (which
    /// brings up its sign-in screen); the read went out once; nothing
    /// waits. THE FAULT: the node client's own sentence handed to the
    /// plugin ("accounts: query refused (401 Unauthorized): ..."), no
    /// sign-in tried, and no terminal led anywhere.
    #[tokio::test]
    async fn a_names_read_whose_renewal_the_node_refuses_tells_that_the_key_was_replaced() {
        let (mut driver, plugin, _home, lines) =
            alices_session("names-replaced", false, SignIn::Refuses, true).await;
        asks_which_account(&mut driver, &plugin, 1);
        let told = answered_within(&mut driver, &plugin, 1, &lines, (1, 1)).await;
        assert_eq!(
            (
                told,
                led_to(&driver),
                count(&lines, LOGIN_LINE),
                count(&lines, READ_LINE),
                driver.naming.len()
            ),
            (Err(REPLACED.to_string()), (false, true, false), 1, 1, 0)
        );
    }

    /// RENEWED ONCE, AND THE CALL MADE AGAIN. The node answers the read of
    /// the names 401 with its sign, and gives a token at the sign-in. The
    /// host signs in once and MAKES THE PLUGIN'S CALL AGAIN, which reads
    /// the names with the token given: the plugin has the account, is told
    /// nothing of the renewal, and no terminal is led anywhere. THE FAULT:
    /// the node client's sentence handed on at the first refusal; the read
    /// sent again with the token the node refused.
    #[tokio::test]
    async fn a_names_read_refused_for_the_sign_in_is_made_again_once_after_one_quiet_renewal() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("names-renewed", false, SignIn::Gives, &takes, true).await;
        takes.the_next_reads_go(&[Then::Refused, Then::Says("200 OK", false, NAMED)]);
        asks_which_account(&mut driver, &plugin, 1);
        let told = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        assert_eq!(
            (
                told,
                count(&played.lines, LOGIN_LINE),
                the_tokens_reads_went_with(&played),
                driver.node.token.get(),
                led_to(&driver)
            ),
            (
                the_account(),
                1,
                went_with(&[OLD, FIRST_GIVEN]),
                Some(FIRST_GIVEN.to_string()),
                (false, false, false)
            )
        );
    }

    /// AND SO WHERE A PLUGIN ASKS WHAT ACCOUNTS ARE CALLED
    /// (`account_names`): the same read, by the other call. Refused with
    /// the sign, renewed for once, asked again with the token given: the
    /// plugin has the name. THE FAULT: the road taken for one of the two
    /// calls and not for the other.
    #[tokio::test]
    async fn what_accounts_are_called_is_read_again_after_one_quiet_renewal_too() {
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("names-called", false, SignIn::Gives, &takes, true).await;
        takes.the_next_reads_go(&[Then::Refused, Then::Says("200 OK", false, NAMED)]);
        let numbers = (vec![the_number()],);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            1,
            "account_names",
            &numbers,
        );
        let told = answered_within(&mut driver, &plugin, 1, &played.lines, (1, 2)).await;
        assert_eq!(
            (
                told,
                count(&played.lines, LOGIN_LINE),
                the_tokens_reads_went_with(&played)
            ),
            (
                Ok(psio::to_pssz(&vec![A_NAME.to_string()])),
                1,
                went_with(&[OLD, FIRST_GIVEN])
            )
        );
    }

    /// NOT TWICE. The node gives a token at the sign-in and answers the
    /// read of the names 401 with its sign again. The plugin is told that
    /// the network no longer takes the sign-in; one sign-in was made; the
    /// read went out twice; and the terminal is led to the sign-in. THE
    /// FAULT: a names read renewed for as often as it is refused; one not
    /// counted as sent again, whose second refusal begins a second
    /// sign-in.
    #[tokio::test]
    async fn a_names_read_refused_again_after_the_renewal_is_told_and_not_renewed_for_twice() {
        let (mut driver, plugin, _home, lines) =
            alices_session("names-not-twice", false, SignIn::Gives, false).await;
        asks_which_account(&mut driver, &plugin, 1);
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

    /// A REFUSAL THAT IS NOT THE SIGN-IN'S IS TOLD AS A READ'S, AND NOTHING
    /// IS SIGNED. The node takes the session's token. The Accounts service
    /// fails one read of the names (500) and refuses the next of its own
    /// (401, in its words, WITHOUT the node's sign). Each call is told a
    /// failure of the kind `refused`, with the status and the words, as a
    /// plugin's read of its own service is; nothing is signed; nobody is
    /// led anywhere; and the call after them is answered, with the token
    /// the session held. THE FAULT: the node client's own sentence, which
    /// names no kind ("accounts: query refused (500 ...)"); a sign-in made
    /// for a service's own refusal.
    #[tokio::test]
    async fn a_names_read_refused_of_the_services_own_is_told_as_a_reads_refusal_and_signs_nothing()
    {
        let takes = Takes::of(&[OLD, GIVEN]);
        let (mut driver, plugin, _home, played) =
            a_session_at_its_node("names-own-refusal", false, SignIn::Gives, &takes, true).await;
        takes.the_next_reads_go(&[
            Then::Says("500 Internal Server Error", false, AWAY),
            Then::Says("401 Unauthorized", false, MEMBERS_ONLY),
            Then::Says("200 OK", false, NAMED),
        ]);
        let mut told = Vec::new();
        for number in 1..=3 {
            asks_which_account(&mut driver, &plugin, number);
            told.push(answered_within(&mut driver, &plugin, number, &played.lines, (0, 3)).await);
        }
        let failed = "refused: the node refused the query (500): the service is away";
        assert_eq!(
            (
                told,
                count(&played.lines, LOGIN_LINE),
                led_to(&driver),
                the_tokens_reads_went_with(&played)
            ),
            (
                vec![
                    Err(failed.to_string()),
                    Err(SHOPS_401.to_string()),
                    the_account()
                ],
                0,
                (false, false, false),
                went_with(&[OLD, OLD, OLD])
            )
        );
    }

    /// WHERE NOBODY IS SIGNED IN, THE NAMES THE NODE ANSWERED AS NOBODY'S
    /// ARE THE ASKER'S, as a guest's read is. A guest's session holds a
    /// guest's token the node has passed over; the node serves everybody,
    /// and answers the read of the names 200 WITH ITS SIGN. The plugin has
    /// the account; the read went out once, with the guest's token; and no
    /// guest's token was asked for. THE FAULT: a guest told "accounts: the
    /// network no longer takes this sign-in" for a name typed at a node
    /// that serves everybody.
    #[tokio::test]
    async fn a_guests_names_read_the_node_answered_as_nobodys_with_its_sign_is_handed_on() {
        let takes = Takes::of(&[GUEST_GIVEN]);
        let (mut driver, plugin, _home, played, _node) =
            a_guests_session("g-names-200-sign", SignIn::Gives, &takes).await;
        takes.the_next_reads_go(&[Then::Says("200 OK", true, NAMED)]);
        asks_which_account(&mut driver, &plugin, 1);
        let told = answered_within(&mut driver, &plugin, 1, &played.lines, (0, 2)).await;
        assert_eq!(
            (
                told,
                count(&played.lines, GUEST_LINE),
                the_tokens_reads_went_with(&played)
            ),
            (the_account(), 0, went_with(&[A_GUESTS]))
        );
    }

    // -----------------------------------------------------------------
    // WHO ASKS FOR AN APP'S FILE IS SAID ONCE, WHERE THE DRIVER IS MADE,
    // FOR EVERY ROAD A FILE IS ASKED FOR BY: the driver's own
    // ([`Driver::fetched`]), the broker's loader ([`crate::driver::loads`])
    // and the look at what runs ([`Apps::changed`]).

    /// A GUEST'S DRIVER, FOR A TEST THAT HAS AN APP'S FILE FETCHED: nobody
    /// is signed in, the node client holds a guest's token ([`A_GUESTS`]),
    /// and the node runs apart ([`a_node_apart`]); the apps' own way to
    /// the node names it too.
    fn a_guest_that_fetches(name: &str, takes: &Takes) -> (Driver, OwnHome, Played, Apart) {
        let dir = std::env::temp_dir().join(format!(
            "psicl-driver-test-{}-renewal-{name}",
            std::process::id()
        ));
        let (mut driver, _plugin, home) = a_driver_at(dir, false, "", "shop");
        let (mut node, played, apart) = a_node_apart(Vec::new(), SignIn::Gives, takes.clone());
        node.token = driver.node.token.clone();
        node.token.set(Some(A_GUESTS.to_string()));
        driver.node = node;
        apps_reach_the_node(&mut driver);
        (driver, home, played, apart)
    }

    /// What THE BROKER'S LOADER says of `app`'s client plugin: the loader
    /// as a driver makes it, of the apps this driver holds
    /// ([`crate::driver::loads`]).
    fn the_loader_says(driver: &Driver, app: &str) -> String {
        let mut loader = crate::driver::loads(driver.apps.clone());
        match loader(app) {
            Ok(_) => "it was started".to_string(),
            Err(error) => format!("{error:#}"),
        }
    }

    /// THE DRIVER'S OWN LOOK AT WHAT RUNS, ONCE, where shop's VIEW runs as
    /// far as the look knows, started from other bytes than its site has
    /// now: the driver runs until the look has ended. Whether terminal 1
    /// was told that shop's view is to be started again.
    async fn the_look_finds_shops_view_changed(driver: &mut Driver) -> bool {
        let running = crate::apps::Running {
            hash: [0; 32],
            etag: None,
        };
        let shops = ("shop".to_string(), VIEW_FILE.to_string());
        driver.apps.running.lock().unwrap().insert(shops, running);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let end = Instant::now() + Duration::from_secs(60);
        driver.module_check = Duration::ZERO;
        driver.step(Duration::from_millis(50)).await;
        driver.module_check = Duration::from_secs(3600);
        while driver.checking_modules && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let told = &driver.terminal(1).restarted;
        told.iter().any(|(app, plugin)| app == "shop" && !plugin)
    }

    /// What both roads say of the test's module where they TOOK it as
    /// shop's plugin file: it is the smallest module there is, and no
    /// plugin.
    const NO_PLUGIN: &str = "shop does not export `memory`";

    /// A GUEST'S PLUGIN FILE THAT CAME WITH THE SIGN IS READ BY THE LOADER
    /// AS BY THE DRIVER. Shop's file is answered by a server of its own,
    /// which serves everybody: it gives the file to a guest whose token
    /// the node passed over (200, with the sign), twice. Asked by the
    /// driver's own road and by the broker's loader, the file is taken by
    /// both and found to be no plugin; each request went out once, with
    /// the guest's token; no guest's token and no sign-in was asked for.
    /// THE FAULT: the loader's apps not told that nobody is signed in: the
    /// plugin of an app that another app calls is "not taken" for a guest,
    /// for a sign-in nobody made.
    #[test]
    fn a_guests_plugin_file_that_came_with_the_sign_is_read_by_the_loader_as_by_the_driver() {
        let takes = Takes::of(&[GUEST_GIVEN]);
        takes.the_next_plugin_files_go(&[Then::Says("200 OK", true, A_MODULE); 2]);
        let (mut driver, _home, played, _apart) = a_guest_that_fetches("f-guest-loader", &takes);
        let by_the_driver = why_shop_has_no_plugin(&mut driver);
        let by_the_loader = the_loader_says(&driver, "shop");
        assert_eq!(
            (
                by_the_driver.as_str(),
                by_the_loader.as_str(),
                the_tokens_files_were_asked_with(&played),
                count(&played.lines, GUEST_LINE),
                sign_ins(&played)
            ),
            (NO_PLUGIN, NO_PLUGIN, went_with(&[A_GUESTS, A_GUESTS]), 0, 0)
        );
    }

    /// AND BY THE LOOK AT WHAT RUNS. Shop's site gives its view file to a
    /// guest whose token the node passed over (200, with the sign), twice.
    /// Asked by the driver's own road the file is there; and the look at
    /// what runs, which has shop's view as started from other bytes, takes
    /// the file too and tells the terminal that the view is to be started
    /// again. Each request went out once, with the guest's token; no
    /// guest's token and no sign-in was asked for. THE FAULT: the look's
    /// apps not told that nobody is signed in: a guest's app is never
    /// found changed, and what runs keeps running.
    #[tokio::test]
    async fn a_guests_view_file_that_came_with_the_sign_is_read_by_the_look_as_by_the_driver() {
        let takes = Takes::of(&[GUEST_GIVEN]);
        takes.the_next_reads_go(&[Then::Says("200 OK", true, A_MODULE); 2]);
        let (mut driver, _home, played, _apart) = a_guest_that_fetches("f-guest-look", &takes);
        let by_the_driver = shop_has_a_view(&mut driver);
        let by_the_look = the_look_finds_shops_view_changed(&mut driver).await;
        assert_eq!(
            (
                by_the_driver,
                by_the_look,
                the_views_tokens(&played),
                count(&played.lines, GUEST_LINE),
                sign_ins(&played)
            ),
            (true, true, went_with(&[A_GUESTS, A_GUESTS]), 0, 0)
        );
    }

    /// A SIGNED-IN PERSON'S FILE THAT CAME WITH THE SIGN IS STILL TAKEN BY
    /// NEITHER. Alice is signed in; shop's plugin file and its view file
    /// are given to requests whose token the node passed over (200, with
    /// the sign). The loader says that the network no longer takes the
    /// sign-in; the look at what runs finds nothing changed, and the
    /// terminal is not told to start the view again. Each request went out
    /// once, with alice's token, and nothing was signed. THE FAULT: a
    /// signed-in person's apps told that nobody is signed in: what the
    /// node made for nobody is started as alice's plugin, and taken for
    /// the app's new view.
    #[tokio::test]
    async fn a_signed_in_persons_file_that_came_with_the_sign_is_taken_by_neither_the_loader_nor_the_look(
    ) {
        let takes = Takes::of(&[OLD, GIVEN]);
        takes.the_next_plugin_files_go(&[Then::Says("200 OK", true, A_MODULE)]);
        takes.the_next_reads_go(&[Then::Says("200 OK", true, A_MODULE)]);
        let (mut driver, _home, played, _apart) =
            a_session_that_fetches("f-signed-loader", false, SignIn::Gives, &takes);
        let by_the_loader = the_loader_says(&driver, "shop");
        let by_the_look = the_look_finds_shops_view_changed(&mut driver).await;
        let not_taken = format!(
            "shop has no client plugin: shop/client/client-plugin.wasm: {THE_SIGN_IN_IS_NOT_TAKEN}"
        );
        assert_eq!(
            (
                by_the_loader,
                by_the_look,
                the_tokens_files_were_asked_with(&played),
                the_views_tokens(&played),
                sign_ins(&played)
            ),
            (not_taken, false, went_with(&[OLD]), went_with(&[OLD]), 0)
        );
    }

    // -----------------------------------------------------------------
    // A subscription asked before its service's door is known

    /// How a service is asked how it takes a query (its door), as the node
    /// gets it.
    const DOOR_LINE: &str = "GET /pql-schema HTTP/1.1";

    /// A DOOR THE NODE REFUSES WITH NO SIGN: 401 in the words of a node's
    /// gate, which lets a guest ask nothing of most services and says
    /// nothing of a token; and 403.
    const THE_GATES_401: Then = Then::Says(
        "401 Unauthorized",
        false,
        br#"{"error":"sign-in required"}"#,
    );
    const DOOR_403: Then = Then::Says("403 Forbidden", false, MEMBERS_ONLY);

    /// What a guest's subscription to a service's query is told.
    const A_GUEST_FOLLOWS_BLOCKS: &str =
        "not-signed-in: sign in to follow this live: the network tells a guest of blocks only";

    /// SHOP'S PLUGIN SUBSCRIBES, as its request `number`, and the driver
    /// runs until that subscription was told one thing, OR UNTIL THE NODE
    /// WAS ASKED FOR A DOOR MORE THAN `most` TIMES in all: then it ends at
    /// once. What the test has then: how often the node was asked for a
    /// door, the queries on its event sockets, and what the subscription
    /// was told.
    async fn subscribed_at_the_door(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        played: &Played,
        node: &Sockets,
        most: usize,
    ) -> (usize, Vec<(usize, u32, Option<String>)>, Vec<Told>) {
        subscribes(driver, plugin, "shop", number);
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(number).is_empty()
            && count(&played.lines, DOOR_LINE) <= most
            && Instant::now() < end
        {
            driver.step(Duration::from_millis(50)).await;
        }
        (
            count(&played.lines, DOOR_LINE),
            node.queries(),
            what_it_was_told(plugin, number),
        )
    }

    /// A SUBSCRIPTION WHOSE DOOR THE NODE REFUSES GOES AS TEXT, AND THE
    /// DOOR IS ASKED ONCE FOR EACH CALL. Shop's door is not known, and the
    /// node answers it 403. The door is asked once, the query goes to the
    /// event socket as the text it is, and the plugin has its first
    /// answer. The plugin's next subscription asks the door again, once (a
    /// refusal says nothing of the service's door, so nothing of it is
    /// kept), and is answered as the first. THE FAULT: the call made anew
    /// when the door's answer came, which found the door unknown and asked
    /// it again, and so on for as long as the node refused; and the
    /// refusal kept as the service's door.
    #[tokio::test]
    async fn a_subscription_whose_door_is_refused_403_asks_it_once_a_call_and_goes_as_text() {
        let takes = Takes::of(&[OLD]);
        takes.the_next_doors_go(&[DOOR_403; 4]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("door-403", false, SignIn::Gives, &takes).await;
        let first = subscribed_at_the_door(&mut driver, &plugin, 1, &played, &node, 1).await;
        let second = subscribed_at_the_door(&mut driver, &plugin, 2, &played, &node, 2).await;
        assert_eq!(
            (first, second),
            (
                (1, vec![asked(1, OLD)], vec![the_first_answer()]),
                (
                    2,
                    vec![asked(1, OLD), asked(2, OLD)],
                    vec![the_first_answer()]
                )
            )
        );
    }

    /// AND SO WHERE THE DOOR IS ANSWERED 401 WITH NO SIGN, in a gate's
    /// words: the door is asked once, the query goes to the event socket
    /// as text, and the plugin has its first answer. THE FAULT: the same,
    /// the door asked again for as long as the node refused.
    #[tokio::test]
    async fn a_subscription_whose_door_is_refused_401_with_no_sign_asks_it_once_and_goes_as_text() {
        let takes = Takes::of(&[OLD]);
        takes.the_next_doors_go(&[THE_GATES_401; 4]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("door-401", false, SignIn::Gives, &takes).await;
        let came = subscribed_at_the_door(&mut driver, &plugin, 1, &played, &node, 1).await;
        assert_eq!(came, (1, vec![asked(1, OLD)], vec![the_first_answer()]));
    }

    /// A GUEST'S SUBSCRIPTION TO A SERVICE'S QUERY ASKS NO DOOR AND IS TOLD
    /// TO SIGN IN. Nobody is signed in, shop's door is not known, and the
    /// node's gate would answer it 401 with no sign. The door is not asked,
    /// nothing is asked on the event socket, and the plugin is told what a
    /// guest's subscription is told: sign in to follow this live. THE
    /// FAULT: the door asked first, a request whose answer changes nothing
    /// of what a guest is told.
    #[tokio::test]
    async fn a_guests_subscription_asks_no_door_and_is_told_to_sign_in() {
        let takes = Takes::of(&[A_GUESTS]);
        takes.the_next_doors_go(&[THE_GATES_401; 4]);
        let (mut driver, plugin, _home, played, node) =
            a_guests_session("g-door-401", SignIn::Gives, &takes).await;
        let came = subscribed_at_the_door(&mut driver, &plugin, 1, &played, &node, 1).await;
        assert_eq!(
            came,
            (0, vec![], vec![Err(A_GUEST_FOLLOWS_BLOCKS.to_string())])
        );
    }

    /// A SUBSCRIPTION ITS PLUGIN LET GO OF WHILE ITS DOOR WAS ASKED IS NOT
    /// ASKED FOR. Shop's door is not known, and the node holds its answer
    /// back; the plugin lets go of the subscription; the node answers the
    /// door (shop publishes no schema). Nothing is asked for that
    /// subscription: what the node gets on the event socket is bank's
    /// query, asked after, under the first number. And shop's plugin was
    /// told nothing. THE FAULT: the call made when the door's answer came,
    /// whoever still waits for it: a query asked for a subscription nobody
    /// holds, which nothing ends.
    #[tokio::test]
    async fn a_subscription_let_go_of_while_its_door_is_asked_is_not_asked_for() {
        let takes = Takes::of(&[OLD]);
        takes.the_next_doors_go(&[Then::Held]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_with_its_socket("door-let-go", false, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let door = the_read_held_back(&mut driver, &mut played).await;
        let held = door.is_some();
        asks_host(&mut driver, &plugin, "shop", None, 0, CANCEL, &1u64);
        if let Some((door, _)) = door {
            let no_schema = ("404 Not Found", String::new(), Vec::new());
            door.answered(no_schema).await
        }
        let bank = banks_plugin(&mut driver);
        subscribes(&mut driver, &bank, "bank", 1);
        let banks = told(&mut driver, &bank, 1, 1, &played, &node, (0, 2)).await;
        assert_eq!(
            (held, what_it_was_told(&plugin, 1), node.queries(), banks),
            (true, vec![], vec![asked(1, OLD)], vec![the_first_answer()])
        );
    }

    /// ... AND WHERE THE REQUEST FOR ITS DOOR THEN FAILS, NOTHING OF SHOP'S
    /// CAME TO NOTHING. The same, and the node ends the door's connection
    /// with no answer: that request failed as a request. Its subscription
    /// was let go of before any answer, and that counts nothing. Shop's
    /// next subscription, made at once, asks the door (answered 403), goes
    /// as text and has its first answer: nothing is held, shop has no
    /// record, and the first one was told nothing. THE FAULT: the failed
    /// request counted whoever waits for its call: shop's next
    /// subscription is held when it comes back with its door.
    #[tokio::test]
    async fn a_subscription_let_go_of_while_its_door_is_asked_counts_nothing_when_that_request_fails(
    ) {
        let takes = Takes::of(&[OLD]);
        takes.the_next_doors_go(&[Then::Held, DOOR_403]);
        let (mut driver, plugin, _home, mut played, _node) =
            a_session_with_its_socket("door-let-go-failed", false, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let door = the_read_held_back(&mut driver, &mut played).await;
        let asked_for = door.is_some();
        asks_host(&mut driver, &plugin, "shop", None, 0, CANCEL, &1u64);
        // (The node ends that connection with no answer.)
        drop(door);
        subscribes(&mut driver, &plugin, "shop", 2);
        // (Until shop's next one was told something, or is held.)
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(2).is_empty() && driver.held.is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        assert_eq!(
            (
                asked_for,
                what_it_was_told(&plugin, 1),
                what_it_was_told(&plugin, 2),
                driver.held.len(),
                held_back(&driver, "shop"),
                count(&played.lines, DOOR_LINE)
            ),
            (true, vec![], vec![the_first_answer()], 0, None, 2)
        );
    }

    /// A SUBSCRIPTION THAT COMES BACK WITH ITS DOOR IS HELD WHERE ONE OF
    /// ITS APP'S CAME TO NOTHING MEANWHILE, AND KEEPS ITS DOOR. Shop's door
    /// is not known, and the node holds its answer back; a subscription of
    /// shop's comes to nothing; the node answers the door (403: text this
    /// time, and nothing of it is kept). The call is held with what the
    /// door came to: nothing is asked on the event socket. A moment of
    /// shop's after the wait has it asked for, as text, and THE DOOR IS
    /// NOT ASKED A SECOND TIME for that call. THE FAULT: a call that comes
    /// back with its door let through whatever happened meanwhile; a held
    /// call made again without its door, which asks the door again.
    #[tokio::test]
    async fn a_subscription_that_comes_back_with_its_door_is_held_and_keeps_its_door() {
        let takes = Takes::of(&[OLD]);
        takes.the_next_doors_go(&[Then::Held]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_with_its_socket("door-held", false, SignIn::Gives, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        let door = the_read_held_back(&mut driver, &mut played).await;
        let asked_for = door.is_some();
        driver.sub_failed("shop");
        if let Some((door, _)) = door {
            door.answered(says("403 Forbidden", false, MEMBERS_ONLY))
                .await
        }
        // (Until the door's answer is with the driver: the call is held, or its query is with the node.)
        let end = Instant::now() + Duration::from_secs(60);
        while driver.held.is_empty() && node.queries().is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let held = (
            driver.held.len(),
            node.queries(),
            what_it_was_told(&plugin, 1),
        );
        driver.ahead_ms += 2000;
        driver.moment("shop");
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (0, 1)).await;
        assert_eq!(
            (
                asked_for,
                held,
                shops,
                node.queries(),
                count(&played.lines, DOOR_LINE)
            ),
            (
                true,
                (1, vec![], vec![]),
                vec![the_first_answer()],
                vec![asked(1, OLD)],
                1
            )
        );
    }

    /// A DOOR THE NODE REFUSES WITH ITS SIGN that the token was passed
    /// over ([`THE_SIGN`]): 401, as it answers a read whose token it does
    /// not take.
    const DOOR_401_WITH_THE_SIGN: Then = Then::Says("401 Unauthorized", true, b"sign-in required");

    /// A door answered with shop's schema for pql (the schema of the pql
    /// tests' service), with the node's sign (`sign`) or without.
    fn a_schema(sign: bool) -> Then {
        static SCHEMA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        Then::Says(
            "200 OK",
            sign,
            SCHEMA.get_or_init(crate::pql::tests::schema_of_root),
        )
    }

    /// Shop's plugin subscribes to a query that schema has, in GraphQL
    /// text, as its request `number`.
    fn subscribes_to_a_thing(driver: &mut Driver, plugin: &Fake, number: u64) {
        let query = host::Query {
            content_type: host::GRAPHQL.to_string(),
            body: b"{ thing(id: 7) { id } }".to_vec(),
        };
        asks_host(driver, plugin, "shop", None, number, "subscribe", &(query,));
    }

    /// The tokens the requests for a service's door carried, in the order
    /// the node got them.
    fn the_doors_were_asked_with(played: &Played) -> Vec<Option<String>> {
        let requests = played.requests.lock().unwrap();
        requests
            .iter()
            .filter(|request| the_line_of(request) == DOOR_LINE)
            .map(|request| the_token_sent(request))
            .collect()
    }

    /// THE DRIVER RUNS UNTIL THE NODE GOT A QUERY ON AN EVENT SOCKET, or
    /// the plugin's subscription `number` was told something, OR UNTIL THE
    /// NODE GOT MORE sign-ins or more requests for a door than `most`
    /// allows (sign-ins, doors): then it ends at once.
    async fn until_asked_or_told(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        played: &Played,
        node: &Sockets,
        most: (usize, usize),
    ) {
        let end = Instant::now() + Duration::from_secs(60);
        while node.queries().is_empty()
            && plugin.replies(number).is_empty()
            && sign_ins(played) <= most.0
            && count(&played.lines, DOOR_LINE) <= most.1
            && Instant::now() < end
        {
            driver.step(Duration::from_millis(50)).await;
        }
    }

    /// What a test has of a subscription once the node got its query on an
    /// event socket: how many sign-ins the node got, the tokens its doors
    /// were asked with, the queries on its event sockets, and where at
    /// its service each went.
    type Asked = (
        usize,
        Vec<Option<String>>,
        Vec<(usize, u32, Option<String>)>,
        Vec<String>,
    );

    /// SHOP'S PLUGIN SUBSCRIBES to a query shop's schema has, as its
    /// request 1, and the driver runs until the node got a query on an
    /// event socket ([`until_asked_or_told`]: at most one sign-in and two
    /// requests for a door).
    async fn asked_at_the_door(
        driver: &mut Driver,
        plugin: &Fake,
        played: &Played,
        node: &Sockets,
    ) -> Asked {
        subscribes_to_a_thing(driver, plugin, 1);
        until_asked_or_told(driver, plugin, 1, played, node, (1, 2)).await;
        (
            sign_ins(played),
            the_doors_were_asked_with(played),
            node.queries(),
            node.went_to(),
        )
    }

    /// A DOOR REFUSED WITH THE NODE'S SIGN IS THE SIGN-IN'S: RENEWED ONCE,
    /// AND THE DOOR ASKED AGAIN. Shop's door is not known; the node no
    /// longer takes the session's token and refuses the door WITH ITS
    /// SIGN, 401 or on another status. The host signs in again, ONCE, asks
    /// the door again with the token the node gave, and is given shop's
    /// schema: the query goes to the event socket IN THE DOOR'S FORM
    /// (compiled, to `/pql`), naming that token. THE FAULT: the sign not
    /// read at the door: "text this time", and the text sent to `/graphql`
    /// of a service whose door was never learned; or the sign read on a
    /// 401 alone.
    #[tokio::test]
    async fn a_door_refused_with_the_sign_is_asked_again_after_one_renewal_and_the_query_goes_in_its_form(
    ) {
        let mut found = Vec::new();
        for (name, status) in [
            ("door-sign-401", "401 Unauthorized"),
            ("door-sign-403", "403 Forbidden"),
        ] {
            let takes = Takes::of(&[OLD, GIVEN]);
            let refused = Then::Says(status, true, b"sign-in required");
            takes.the_next_doors_go(&[refused, a_schema(false)]);
            let (mut driver, plugin, _home, played, node) =
                a_session_with_its_socket(name, false, SignIn::Gives, &takes).await;
            takes.now(&[GIVEN]);
            found.push(asked_at_the_door(&mut driver, &plugin, &played, &node).await);
        }
        let renewed: Asked = (
            1,
            went_with(&[OLD, FIRST_GIVEN]),
            vec![asked(1, FIRST_GIVEN)],
            vec!["/pql".to_string()],
        );
        assert_eq!(found, [renewed.clone(), renewed]);
    }

    /// A DOOR ANSWERED WITH ITS SCHEMA AND THE SIGN IS THE DOOR. The node
    /// gives shop's schema to a request whose token it passed over (200,
    /// with the sign). The schema is taken (it is the same for everybody)
    /// and NOTHING IS SIGNED for it: the query goes to the event socket in
    /// the door's form, naming the token the session holds; what the node
    /// makes of that token there is that query's own answer. THE FAULT:
    /// the sign read on a success at the door: a sign-in made before any
    /// request of the session's own was refused.
    #[tokio::test]
    async fn a_door_answered_with_the_sign_and_its_schema_is_the_door_and_nothing_is_signed() {
        let takes = Takes::of(&[OLD, GIVEN]);
        takes.the_next_doors_go(&[a_schema(true)]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("door-200-sign", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        let came = asked_at_the_door(&mut driver, &plugin, &played, &node).await;
        let taken: Asked = (
            0,
            went_with(&[OLD]),
            vec![asked(1, OLD)],
            vec!["/pql".to_string()],
        );
        assert_eq!(came, taken);
    }

    /// A DOOR REFUSED WITH THE SIGN ONCE MORE AFTER THE RENEWAL ENDS AS A
    /// READ DOES. The node answers the door 401 with its sign, and so
    /// again when the door is asked with the token the sign-in gave. The
    /// plugin is told that the network no longer takes the sign-in, in a
    /// read's words; one sign-in was made; the door was asked twice and
    /// NOT A THIRD TIME; nothing was asked on the event socket. THE FAULT:
    /// the sign not read at the door, and the query asked as text; or a
    /// second sign-in made for the same call.
    #[tokio::test]
    async fn a_door_refused_with_the_sign_again_after_the_renewal_is_told_as_a_read_and_not_asked_a_third_time(
    ) {
        let takes = Takes::of(&[OLD, GIVEN]);
        takes.the_next_doors_go(&[DOOR_401_WITH_THE_SIGN; 3]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("door-sign-twice", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        until_asked_or_told(&mut driver, &plugin, 1, &played, &node, (1, 2)).await;
        assert_eq!(
            (
                what_it_was_told(&plugin, 1),
                sign_ins(&played),
                the_doors_were_asked_with(&played),
                node.queries()
            ),
            (
                vec![Err(NOT_TAKEN.to_string())],
                1,
                went_with(&[OLD, FIRST_GIVEN]),
                vec![]
            )
        );
    }

    /// A SUBSCRIPTION THAT ENDS AT ITS DOOR CAME TO NOTHING, as one the
    /// node refused on the event socket did. The door is refused with the
    /// node's sign, and so again after the renewal: the plugin is told,
    /// and the subscription is counted, so the app's next ones are held
    /// for the person's next moment in it ([`held_back`]). THE FAULT: an
    /// end before the event socket counted for nothing: a plugin that
    /// subscribes again at once has the door asked for in every turn.
    #[tokio::test]
    async fn a_subscription_whose_door_is_refused_again_after_the_renewal_came_to_nothing() {
        let takes = Takes::of(&[OLD, GIVEN]);
        takes.the_next_doors_go(&[DOOR_401_WITH_THE_SIGN; 3]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("door-twice-counted", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        until_asked_or_told(&mut driver, &plugin, 1, &played, &node, (1, 2)).await;
        assert_eq!(
            (what_it_was_told(&plugin, 1), held_back(&driver, "shop")),
            (vec![Err(NOT_TAKEN.to_string())], Some(1))
        );
    }

    /// AND SO WHERE THE RENEWAL'S SIGN-IN COULD NOT BE MADE: the door is
    /// refused with the node's sign, the node answers the sign-in with a
    /// failure of its own, the plugin is told that the network no longer
    /// takes the sign-in, and the subscription is counted. THE FAULT: the
    /// same, where the call ends with the renewal.
    #[tokio::test]
    async fn a_subscription_whose_door_is_refused_where_no_sign_in_can_be_made_came_to_nothing() {
        let takes = Takes::of(&[OLD]);
        takes.the_next_doors_go(&[DOOR_401_WITH_THE_SIGN; 3]);
        let (mut driver, plugin, _home, played, node) =
            a_session_with_its_socket("door-not-made-counted", false, SignIn::Fails, &takes).await;
        subscribes(&mut driver, &plugin, "shop", 1);
        until_asked_or_told(&mut driver, &plugin, 1, &played, &node, (1, 2)).await;
        assert_eq!(
            (what_it_was_told(&plugin, 1), held_back(&driver, "shop")),
            (vec![Err(NOT_TAKEN.to_string())], Some(1))
        );
    }

    /// A DOOR'S REFUSAL IS OF THE TOKEN ITS REQUEST WENT WITH. Shop's door
    /// is asked with the session's token, which the node no longer takes,
    /// and the node holds its answer back. Meanwhile a read of the
    /// plugin's is refused, the host signs in again, once, and the read is
    /// answered. Then the door's answer comes: 401 with the sign, for the
    /// token that request carried. That token is the session's no more:
    /// NOTHING IS SIGNED FOR IT. The call is made again with the token
    /// held, and the plugin has its first answer: one sign-in in all. THE
    /// FAULT: the refusal taken as one of the token the session holds when
    /// the answer comes: the token the sign-in just gave judged, or a
    /// second sign-in made.
    #[tokio::test]
    async fn a_doors_refusal_that_comes_after_anothers_renewal_is_of_the_token_it_went_with() {
        let takes = Takes::of(&[OLD, GIVEN]);
        takes.the_next_doors_go(&[Then::Held]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_with_its_socket("door-sign-late", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        subscribes(&mut driver, &plugin, "shop", 1);
        let door = the_read_held_back(&mut driver, &mut played).await;
        let held = door.is_some();
        reads(&mut driver, &plugin, 2, "query");
        let read = answered_within(&mut driver, &plugin, 2, &played.lines, (1, 2)).await;
        if let Some((door, _)) = door {
            door.answered(says("401 Unauthorized", true, b"sign-in required"))
                .await
        }
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (1, 2)).await;
        assert_eq!(
            (held, read, shops, sign_ins(&played), node.queries()),
            (
                true,
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                vec![the_first_answer()],
                1,
                vec![asked(1, FIRST_GIVEN)]
            )
        );
    }

    /// SHOP'S SUBSCRIPTION 1 IS ASKED FOR, AND THE NODE HOLDS ITS DOOR'S
    /// ANSWER BACK: the door was asked with the session's token. That
    /// request, as the node holds it (none: the node came to hold none).
    async fn shops_door_is_held_back(
        driver: &mut Driver,
        plugin: &Fake,
        played: &mut Played,
    ) -> Option<(HeldBack, Option<String>)> {
        subscribes(driver, plugin, "shop", 1);
        the_read_held_back(driver, played).await
    }

    /// SHOP'S SUBSCRIPTION 1 IS HELD AFTER THE RENEWAL MADE IT AGAIN. The
    /// node holds its door's answer back (`door`); a subscription of
    /// shop's comes to nothing; the node refuses the door WITH ITS SIGN.
    /// The host signs in again and the call is made again: it is held,
    /// and nothing is sent for it. The driver runs until the call is held,
    /// OR UNTIL THE PLUGIN WAS TOLD SOMETHING, OR THE NODE GOT MORE THAN
    /// one sign-in or `doors` requests for a door: then it ends at once.
    /// How many calls are held then, and for how many the renewal keeps
    /// whose token a send again went with ([`Again`]).
    async fn held_after_the_renewal_made_it_again(
        driver: &mut Driver,
        plugin: &Fake,
        played: &Played,
        door: Option<(HeldBack, Option<String>)>,
        doors: usize,
    ) -> (usize, usize) {
        driver.sub_failed("shop");
        if let Some((door, _)) = door {
            door.answered(says("401 Unauthorized", true, b"sign-in required"))
                .await
        }
        let end = Instant::now() + Duration::from_secs(60);
        while driver.held.is_empty()
            && plugin.replies(1).is_empty()
            && sign_ins(played) <= 1
            && count(&played.lines, DOOR_LINE) <= doors
            && Instant::now() < end
        {
            driver.step(Duration::from_millis(50)).await;
        }
        (driver.held.len(), driver.renewal.again.len())
    }

    /// A CALL THE RENEWAL MADE AGAIN AND THAT IS HELD WAS NOT SENT: THE
    /// RENEWAL KEEPS NOTHING FOR IT. Shop's subscription is held after the
    /// renewal made it again ([`held_after_the_renewal_made_it_again`]):
    /// one call is held, and the renewal keeps whose token a send went
    /// with for NONE. The plugin lets go of the subscription: nothing is
    /// held, and nothing is left behind for a call no answer will come
    /// for. THE FAULT: what the renewal wrote for the send kept at the
    /// hold, where nothing was sent.
    #[tokio::test]
    async fn a_call_the_renewal_made_again_and_that_is_held_was_not_sent_and_nothing_is_kept_for_it(
    ) {
        let takes = Takes::of(&[OLD, GIVEN]);
        takes.the_next_doors_go(&[Then::Held]);
        let (mut driver, plugin, _home, mut played, _node) =
            a_session_with_its_socket("again-held", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        let door = shops_door_is_held_back(&mut driver, &plugin, &mut played).await;
        let held =
            held_after_the_renewal_made_it_again(&mut driver, &plugin, &played, door, 1).await;
        asks_host(&mut driver, &plugin, "shop", None, 0, CANCEL, &1u64);
        assert_eq!(
            (held, (driver.held.len(), driver.renewal.again.len())),
            ((1, 0), (0, 0))
        );
    }

    /// PASSED ON, SUCH A CALL GOES AS A FIRST SEND: REFUSED FOR THE
    /// SIGN-IN, IT IS RENEWED FOR. Shop's door is asked for its
    /// subscription with the session's token, and the node holds the
    /// answer back; a read of shop's goes out with that token, and the
    /// node holds its answer back too. The door is refused with the
    /// node's sign: the host signs in again, and the subscription, made
    /// again, is held ([`held_after_the_renewal_made_it_again`]). Then the
    /// node refuses the read: it is sent again with the token the renewal
    /// gave and answered, the node's word that it takes that token. LATER
    /// THAT TOKEN'S TIME IS OVER. A moment of shop's after the wait passes
    /// the held call on: the subscription is asked for on the event
    /// socket with that token, and the node answers 401. THE HOST SIGNS IN
    /// AGAIN, QUIETLY: the subscription is asked for with the second
    /// token given, and its plugin has the first answer. Two sign-ins in
    /// all, and nobody is led anywhere. THE FAULT: the same: what the
    /// renewal wrote for a send that was never made, kept at the hold.
    /// Then this refusal is taken for one of a send again with the token
    /// given (a renewal that did not help): the plugin is told that the
    /// network no longer takes the sign-in, and the terminal is led to
    /// its sign-in screen, with the key open and one sign-in made.
    #[tokio::test]
    async fn a_held_call_the_renewal_made_again_goes_as_a_first_send_when_a_moment_passes_it_on() {
        let takes = Takes::of(&[OLD, GIVEN]);
        takes.the_next_doors_go(&[Then::Held]);
        takes.the_next_reads_go(&[Then::Held]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_with_its_socket("again-held-first", false, SignIn::Gives, &takes).await;
        takes.now(&[GIVEN]);
        let door = shops_door_is_held_back(&mut driver, &plugin, &mut played).await;
        reads(&mut driver, &plugin, 2, "query");
        let read = the_read_held_back(&mut driver, &mut played).await;
        // (How many calls are held; what the renewal keeps for them is
        // the test's above.)
        let (held, _) =
            held_after_the_renewal_made_it_again(&mut driver, &plugin, &played, door, 2).await;
        let_go(read, false).await;
        let read = answered_within(&mut driver, &plugin, 2, &played.lines, (1, 2)).await;
        // That token's time is over; the node takes the next it gives.
        takes.now(&[SECOND_GIVEN]);
        driver.ahead_ms += 2000;
        driver.moment("shop");
        let shops = told(&mut driver, &plugin, 1, 1, &played, &node, (2, 2)).await;
        assert_eq!(
            (
                held,
                read,
                shops,
                sign_ins(&played),
                node.queries(),
                led_to(&driver)
            ),
            (
                1,
                Ok(psio::to_pssz(&ANSWER.to_vec())),
                vec![the_first_answer()],
                2,
                vec![asked(1, FIRST_GIVEN), asked(1, SECOND_GIVEN)],
                (false, false, false)
            )
        );
    }

    // -----------------------------------------------------------------
    // A command at the hold ([`Driver::not_live`]), at a node: what is on
    // its way to the node, or from it, is waited for.

    /// What a command is told that ends because the updates of `apps` are
    /// on hold and nothing is on its way, as a run of one command is told
    /// it (which these tests' commands are).
    fn told_not_live(apps: &str) -> String {
        format!("not-live: updates of {apps} are on hold since a subscription came to nothing, and this command has no answer. This run does not ask again; a new run asks again at once.")
    }

    /// What a command's call came to, with an error as its words.
    type Came = std::result::Result<String, String>;

    /// A COMMAND IS RUN (the probe's `other`, asked of `app`'s plugin as
    /// its view would) AT A NODE THAT HOLDS A REQUEST'S ANSWER BACK. The
    /// command's call runs until the node holds one; then the node answers
    /// it `answer` (none: it ends the connection with no answer, and the
    /// request has failed), and the call runs on. WHETHER THE COMMAND
    /// WAITED until the node held the request (false: it ended before),
    /// and what it came to (none: it did not end within a minute of the
    /// answer).
    async fn a_command_across_a_held_request(
        driver: &mut Driver,
        played: &mut Played,
        app: &str,
        answer: Option<(&'static str, String, Vec<u8>)>,
    ) -> (bool, Option<Came>) {
        let plugin = crate::reflect::tests::plugin_of(app);
        let mut events = std::collections::VecDeque::new();
        let mut call = std::pin::pin!(plugin.call(driver, "other", r#"{"x":7}"#, &mut events));
        let within = Duration::from_secs(60);
        let held = tokio::select! {
            biased;
            ended = &mut call => Err(ended),
            held = tokio::time::timeout(within, played.held.recv()) => Ok(held),
        };
        let ended = match held {
            Err(ended) => return (false, Some(ended.map_err(|error| format!("{error:#}")))),
            Ok(Ok(Some(held))) => {
                match answer {
                    Some(answer) => held.answered(answer).await,
                    None => drop(held),
                }
                tokio::time::timeout(within, &mut call).await.ok()
            }
            Ok(_) => None,
        };
        let ended = ended.map(|ended| ended.map_err(|error| format!("{error:#}")));
        (true, ended)
    }

    /// SHOP'S PLUGIN, PLAYED, FOR A COMMAND THAT SENDS A TRANSACTION: asked
    /// by the command (the probe's `other`) it sends a transaction of one
    /// action of its own while it serves the command, and subscribes. When
    /// the transaction's answer comes it answers the command (`answers`),
    /// or says nothing more: it waits for its subscription.
    fn a_shop_that_pays(answers: bool) -> impl psibase_broker::ModuleIo + 'static {
        use crate::driver::tests::{a_subscription_to, its_answer_to, to_the_host, Acting};
        let mut command = None;
        Acting::of(
            move |instance, heard| match (heard.in_reply_to, heard.method.as_str()) {
                (None, "other") => {
                    command = Some(heard.request);
                    let pays = psio::to_pssz(&(pay(),));
                    vec![
                        to_the_host(instance, command, 61, "submit", pays),
                        a_subscription_to(instance, 62, "{ orders }"),
                    ]
                }
                // The transaction's answer.
                (Some(61), _) if answers => {
                    let command = command.take();
                    let answer = command.map(|command| its_answer_to(instance, command));
                    answer.into_iter().collect()
                }
                _ => Vec::new(),
            },
        )
    }

    /// A COMMAND OF SHOP'S THAT SENDS A TRANSACTION, WITH ONE OF SHOP'S
    /// SUBSCRIPTIONS HELD. One of shop's subscriptions came to nothing a
    /// moment ago. The command asks shop's plugin ([`a_shop_that_pays`]),
    /// which sends a transaction and subscribes: that subscription is
    /// held. THE NODE HOLDS THE PUSH'S ANSWER BACK; then it answers as
    /// `how` says. THE RUN ENDS as a command's does ([`the_run_ends`]).
    /// Whether the command waited for the node to have the push, how its
    /// run ended (none: the command did not end), and how often the node
    /// got a push.
    async fn a_command_that_pays_at_the_hold(
        name: &str,
        answers: bool,
        how: Push,
    ) -> (bool, Option<Ended>, usize) {
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_pushes_go(&[Push::Held]);
        let (mut driver, _plugin, home, mut played) =
            a_session_at_its_node(name, false, SignIn::Gives, &takes, true).await;
        // (A command's run: shop has no view here, and the command stands
        // in for it. As in [`shops_view_is_open`]: no fuel app, and this
        // client's state is of block 70.)
        driver.stand_in("shop");
        driver.broker.set_fuel_app("");
        driver.told_of = 70;
        driver.sub_failed("shop");
        let said = error_stream(&mut driver);
        let shop = a_shop_that_pays(answers);
        driver.broker.add_plugin("shop", Box::new(shop));
        driver.settle();
        let says = Some(a_pushs_answer(how));
        let (waited, came) =
            a_command_across_a_held_request(&mut driver, &mut played, "shop", says).await;
        let ended = came.map(|came| the_run_ends(&mut driver, &home, &said, came));
        (waited, ended, pushes(&played.lines))
    }

    /// HOW A COMMAND'S RUN ENDED ([`the_run_ends`]).
    #[derive(Debug, PartialEq)]
    struct Ended {
        /// What the command came to: its answer, or its failure's words.
        came: Came,
        /// The exit status of a run that failed. None: the command was
        /// answered, and its run does not fail.
        status: Option<i32>,
        /// What the run said on its error stream, a line each, from when
        /// the test began to listen.
        said: Vec<String>,
        /// The block that is written down for the command after this one.
        /// 0: none is.
        written: u32,
    }

    /// As [`Ended`] is written in a test.
    fn ended(came: Came, status: Option<i32>, said: &[&str], written: u32) -> Option<Ended> {
        Some(Ended {
            came,
            status,
            said: said.iter().map(|line| line.to_string()).collect(),
            written,
        })
    }

    /// A COMMAND'S RUN ENDS, having come to `came`, AS `psicl call` AND
    /// `psicl <app> <command>` END ONE: by the function they end by
    /// (`crate::command_ended`), which says what is known of the
    /// transactions that were sent, writes an applied block down (here in
    /// a file of the test's home) and gives a failed run its status
    /// (`crate::status_of`: what the process ends with). `said`: the
    /// driver's error stream, as the test listens to it
    /// ([`error_stream`]).
    fn the_run_ends(
        driver: &mut Driver,
        home: &OwnHome,
        said: &std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        came: Came,
    ) -> Ended {
        let file = crate::floor_record::file(&home.0);
        let came = came.map_err(|words| anyhow!("{words}"));
        let came = crate::command_ended(Some(file.as_path()), driver, came);
        let status = came.as_ref().err().map(crate::status_of);
        let said = said.lock().unwrap().clone();
        Ended {
            came: came.map_err(|error| format!("{error:#}")),
            status,
            said,
            written: crate::floor_record::stated(&file, crate::driver::now_ms()),
        }
    }

    /// What a run says of a transaction of the command's own that was
    /// applied by the node of these tests ([`Push::Applied`]).
    const APPLIED_IN_70: &str = "applied in block 70";

    /// A PUSH IS NEVER CUT OFF. The command's plugin has sent a transaction
    /// and its push is at the node, unanswered, while a subscription of
    /// the app's is held: the node owes the push its answer, and THE
    /// COMMAND WAITS. The node says that it was applied, the plugin
    /// answers the command, and the command has its answer. Pushed once.
    /// ITS RUN DOES NOT FAIL: it says the block the transaction is in and
    /// writes it down for the command after it.
    /// THE FAULTS: only a subscription counted as something owed: the
    /// command ends as "not live" with its transaction at the node; and
    /// the block not said, or not written down.
    #[tokio::test]
    async fn a_command_whose_push_is_at_the_node_waits_for_it_though_a_subscription_is_held() {
        let came = a_command_that_pays_at_the_hold("m-push", true, Push::Applied).await;
        let answered = ended(Ok("null".to_string()), None, &[APPLIED_IN_70], 70);
        assert_eq!(came, (true, answered, 1));
    }

    /// WHERE A TRANSACTION OF THE COMMAND'S WAS APPLIED AND THE COMMAND THEN
    /// ENDS AT THE HOLD, THE WORDS SAY SO. The same, and the plugin does
    /// not answer the command when the transaction's answer comes: it
    /// waits for its subscription, which is held. Nothing is owed any
    /// more: the command ends in the fixed words, WITH THE SENTENCE THAT
    /// THE TRANSACTION IT SENT WAS APPLIED, so that whoever reads them
    /// does not send it again. ITS RUN FAILS WITH THE STATUS OF A FAILED
    /// COMMAND WHOSE TRANSACTION WAS APPLIED, and before it ends the block
    /// is said and written down exactly as after a command that was
    /// answered (the test above). THE FAULTS: the sentence left out; the
    /// transaction not kept as this command's; the plain failure's
    /// status; and the block not said, or not written down, where the
    /// command failed. (A command that sent none is told the words
    /// without the sentence: every other test of these words.)
    #[tokio::test]
    async fn a_command_that_ends_at_the_hold_after_its_transaction_was_applied_says_so() {
        let came = a_command_that_pays_at_the_hold("m-applied", false, Push::Applied).await;
        let mut words = told_not_live("shop");
        words.push_str(" The transaction this command sent was applied.");
        let failed = ended(Err(words), Some(status::APPLIED), &[APPLIED_IN_70], 70);
        assert_eq!(came, (true, failed, 1));
    }

    /// ... AND ONLY THEN. The same, and the node does not try the
    /// transaction (its head did not get to the block in its time): the
    /// plugin is told so and waits on for its subscription. The command
    /// ends in the fixed words WITHOUT that sentence, its run with THE
    /// PLAIN FAILURE'S STATUS, and nothing is said or written down of a
    /// block: the transaction is known not to be applied. THE FAULTS: a
    /// transaction that ended otherwise counted as applied; and one the
    /// node did not try counted as one whose outcome is not known.
    #[tokio::test]
    async fn a_command_whose_transaction_was_not_applied_is_not_told_that_it_was() {
        let came = a_command_that_pays_at_the_hold("m-not-applied", false, Push::TooLate).await;
        let failed = ended(Err(told_not_live("shop")), Some(status::FAILED), &[], 0);
        assert_eq!(came, (true, failed, 1));
    }

    /// SHOP'S PLUGIN, PLAYED, FOR A TRANSACTION THAT IS ANOTHER REQUEST'S.
    /// It is asked twice (the probe's `other`) and answers neither. The
    /// first request it keeps open and does nothing for. Asked the second
    /// time it sends a transaction of one action of its own WHILE IT
    /// SERVES THE FIRST, and subscribes. When the transaction's answer
    /// comes it says nothing more: it waits for its subscription.
    fn a_shop_that_pays_for_an_earlier_request() -> impl psibase_broker::ModuleIo + 'static {
        use crate::driver::tests::{a_subscription_to, to_the_host, Acting};
        let mut earlier: Option<u64> = None;
        Acting::of(
            move |instance, heard| match (heard.in_reply_to, heard.method.as_str()) {
                (None, "other") if earlier.is_none() => {
                    earlier = Some(heard.request);
                    Vec::new()
                }
                (None, "other") => {
                    let pays = psio::to_pssz(&(pay(),));
                    vec![
                        to_the_host(instance, earlier, 61, "submit", pays),
                        a_subscription_to(instance, 62, "{ orders }"),
                    ]
                }
                _ => Vec::new(),
            },
        )
    }

    /// ... AND ONLY OF A TRANSACTION THAT COMMAND SENT. One of shop's
    /// subscriptions came to nothing a moment ago, and a request that is
    /// not the command's is open at shop's plugin, asked as shop's view
    /// would. The command asks the plugin, which sends a transaction FOR
    /// THAT OTHER REQUEST and subscribes: the subscription is held. The
    /// push is at the node, so the command waits; the node says that it
    /// was applied, and nothing is on its way any more. The command ends
    /// in the fixed words WITHOUT the sentence: the transaction that was
    /// applied is not one it sent. Pushed once. ITS RUN ENDS WITH THE
    /// PLAIN FAILURE'S STATUS, AND NOTHING IS SAID OR WRITTEN DOWN AS
    /// APPLIED: another view's request is none of this command's.
    /// THE FAULTS: every transaction sent while a command waits kept as
    /// that command's; and the driver's own last applied block taken for
    /// the command's, whoever sent the transaction.
    #[tokio::test]
    async fn a_command_is_not_told_that_another_requests_transaction_was_applied() {
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_pushes_go(&[Push::Held]);
        let (mut driver, _plugin, home, mut played) =
            a_session_at_its_node("m-another-requests", false, SignIn::Gives, &takes, true).await;
        // (As in [`a_command_that_pays_at_the_hold`].)
        driver.stand_in("shop");
        driver.broker.set_fuel_app("");
        driver.told_of = 70;
        driver.sub_failed("shop");
        let said = error_stream(&mut driver);
        let shop = a_shop_that_pays_for_an_earlier_request();
        driver.broker.add_plugin("shop", Box::new(shop));
        driver.settle();
        // The other request: no command of this run waits for it.
        let from = psibase_client_plugin::envelope::view_address("shop");
        driver
            .broker
            .request_as(&from, "shop", "other", psio::to_pssz(&(7u32,)));
        driver.settle();
        let says = Some(a_pushs_answer(Push::Applied));
        let (waited, came) =
            a_command_across_a_held_request(&mut driver, &mut played, "shop", says).await;
        let run = came.map(|came| the_run_ends(&mut driver, &home, &said, came));
        let failed = ended(Err(told_not_live("shop")), Some(status::FAILED), &[], 0);
        assert_eq!((waited, run, pushes(&played.lines)), (true, failed, 1));
    }

    // -----------------------------------------------------------------
    // How a command's run ends, and what a session's line says, by what
    // is known of the transactions that were sent while the command ran
    // ([`Driver::known`]). AT A NODE THAT LISTENS ON A UNIX SOCKET and
    // binds no port ([`a_run_at_a_socket`]).

    /// WHAT SHOP'S PLAYED PLUGIN DOES FOR A COMMAND, said by the command's
    /// number, a sum of these ([`a_shop_told_by_the_command`]).
    const PAYS_ONCE: u32 = 1;
    const PAYS_TWICE: u32 = 2;
    const OF_ITS_OWN_ACCORD: u32 = 4;
    const SUBSCRIBES: u32 = 8;
    const THEN_ANSWERS: u32 = 16;
    const THEN_FAILS: u32 = 32;

    /// The words shop's played plugin fails a command in; and the words it
    /// sends a transaction in the background under.
    const NOT_PLACED: &str = "the order was not placed";
    const RENT: &str = "pay the rent that is due";

    /// What a run says of a transaction shop's plugin sent in the
    /// background that was applied: the person is told of it when its
    /// answer comes (`crate::background::Told`), and the run says its
    /// block and whose it was when it ends.
    const TOLD_OF_THE_RENT: &str =
        "shop sent a background transaction. It was applied. shop says: pay the rent that is due";
    const SHOPS_OWN_IN_70: &str =
        "applied in block 70: a transaction shop sent of its own accord while this command ran";
    /// And what a failed run says where the outcome of one is not known.
    const NO_WORD_OF_ONE: &str = "the outcome of a transaction sent while this command ran is not known: look before sending it again";

    /// SHOP'S PLUGIN, PLAYED, FOR COMMANDS THAT SAY WHAT IT DOES. Asked by
    /// a command (the probe's `other`, with the number `x`):
    ///   - [`SUBSCRIBES`]: it subscribes, at once;
    ///   - it sends transactions of one action of its own, ONE AFTER
    ///     ANOTHER, each when the one before has its answer, whatever the
    ///     answer is: first, with [`OF_ITS_OWN_ACCORD`], one that serves no
    ///     request, in the background (`submit_under`, with the words
    ///     [`RENT`]); then [`PAYS_ONCE`] or [`PAYS_TWICE`]: so many WHILE
    ///     IT SERVES THE COMMAND;
    ///   - when the last of them has its answer (or at once, where it sends
    ///     none): [`THEN_ANSWERS`]: it answers the command;
    ///     [`THEN_FAILS`]: it fails the command, in the words
    ///     [`NOT_PLACED`]; neither: it says nothing more.
    fn a_shop_told_by_the_command() -> impl psibase_broker::ModuleIo + 'static {
        use crate::driver::tests::{a_subscription_to, its_answer_to, to_the_host, Acting};
        use psibase_client_plugin::envelope::Envelope;
        // The command it serves (its request, and its number `x`); whether
        // the one of its own accord is still to send, and how many for the
        // command; the request of its own whose answer it waits for; and
        // the last number it gave a request of its own.
        let mut command: Option<(u64, u32)> = None;
        let (mut own, mut left) = (false, 0);
        let mut waits: Option<u64> = None;
        let mut number = 60;
        Acting::of(move |instance, heard| {
            let mut says = Vec::new();
            match (heard.in_reply_to, heard.method.as_str()) {
                (None, "other") => {
                    let (x,): (u32,) = psio::from_pssz(&heard.body).unwrap();
                    command = Some((heard.request, x));
                    (own, left) = (x & OF_ITS_OWN_ACCORD != 0, x & 3);
                    if x & SUBSCRIBES != 0 {
                        number += 1;
                        says.push(a_subscription_to(instance, number, "{ orders }"));
                    }
                }
                (Some(answered), _) if Some(answered) == waits => waits = None,
                _ => return says,
            }
            let Some((request, x)) = command else {
                return says;
            };
            number += 1;
            if own {
                own = false;
                waits = Some(number);
                let sends = psio::to_pssz(&(pay(), RENT.to_string()));
                says.push(to_the_host(instance, None, number, "submit_under", sends));
            } else if left > 0 {
                left -= 1;
                waits = Some(number);
                let (serves, sends) = (Some(request), psio::to_pssz(&(pay(),)));
                says.push(to_the_host(instance, serves, number, "submit", sends));
            } else {
                command = None;
                if x & THEN_ANSWERS != 0 {
                    says.push(its_answer_to(instance, request));
                } else if x & THEN_FAILS != 0 {
                    says.push(Envelope {
                        instance,
                        in_reply_to: Some(request),
                        method: ERROR.to_string(),
                        body: psio::to_pssz(&NOT_PLACED.to_string()),
                        ..Envelope::default()
                    });
                }
            }
            says
        })
    }

    /// What a run said on its error stream, as a test listens to it
    /// ([`error_stream`]).
    type ErrorStream = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    /// ALICE'S SESSION FOR A COMMAND'S RUN OF SHOP'S, AT A NODE THAT
    /// LISTENS ON A UNIX SOCKET in the test's home and binds no port
    /// ([`such_a_node`]): as [`a_session_at_its_node`] makes one, her key
    /// open. The home is a short folder of the test's own (a socket's
    /// path has a small bound), removed with it. The command stands in
    /// for shop's view; there is no fuel app; this client's state is of
    /// block 70; shop's plugin is the played one that does what a command
    /// says ([`a_shop_told_by_the_command`]); and the test listens to the
    /// run's error stream from here on.
    async fn a_run_at_a_socket(
        name: &str,
        sign_in: SignIn,
        takes: &Takes,
    ) -> (Driver, OwnHome, Played, ErrorStream) {
        let dir = format!("/tmp/psicl-ns-{}-{name}", std::process::id());
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::remove_dir_all(&dir);
        let (mut driver, _plugin, home) = a_driver_at(dir, false, "alice", "shop");
        alice_can_sign(&mut driver, &home);
        let record = the_users_record(&driver);
        let socket = home.0.join("node");
        let (mut node, played) =
            such_a_node(Some(socket.as_path()), record, sign_in, takes.clone()).await;
        node.token = driver.node.token.clone();
        node.token.set(Some(OLD.to_string()));
        driver.node = node;
        the_home_says(&home, OLD, 4);
        driver.note_session();
        driver.stand_in("shop");
        driver.broker.set_fuel_app("");
        driver.told_of = 70;
        let said = error_stream(&mut driver);
        let shop = a_shop_told_by_the_command();
        driver.broker.add_plugin("shop", Box::new(shop));
        driver.settle();
        (driver, home, played, said)
    }

    /// "Background transactions" is switched on for shop, by the driver's
    /// user on its network.
    fn shop_may_send_in_the_background(driver: &Driver) {
        crate::background::Switches::of(&driver.home, &driver.chain, &driver.user)
            .set("shop", true, Some("Pay your rent when it is due"), 1)
            .unwrap();
    }

    /// `runs` RUNS AT A NODE THAT ENDS THE CONNECTION, UNANSWERED, OF EVERY
    /// REQUEST IT HOLDS BACK MEANWHILE (`held`: the request has failed,
    /// and its client has no word of what became of it). What `runs` came
    /// to; none: it did not end within a minute.
    async fn with_no_word_of_what_the_node_holds<T>(
        held: &mut tokio::sync::mpsc::UnboundedReceiver<HeldBack>,
        runs: impl std::future::Future<Output = T>,
    ) -> Option<T> {
        let mut runs = std::pin::pin!(runs);
        let ends = async {
            loop {
                tokio::select! {
                    biased;
                    ended = &mut runs => return ended,
                    Some(request) = held.recv() => drop(request),
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(60), ends)
            .await
            .ok()
    }

    /// A COMMAND OF SHOP'S IS RUN, with the number `x` (what its plugin
    /// does for it), at a node that gives no word of what it holds back
    /// ([`with_no_word_of_what_the_node_holds`]), AND ITS RUN ENDS
    /// ([`the_run_ends`]). None: the command did not end.
    async fn a_run_of(
        driver: &mut Driver,
        home: &OwnHome,
        played: &mut Played,
        said: &ErrorStream,
        x: u32,
    ) -> Option<Ended> {
        let plugin = crate::reflect::tests::plugin_of("shop");
        let mut events = std::collections::VecDeque::new();
        let json = format!(r#"{{"x":{x}}}"#);
        let call = plugin.call(driver, "other", &json, &mut events);
        let came = with_no_word_of_what_the_node_holds(&mut played.held, call).await?;
        let came = came.map_err(|error| format!("{error:#}"));
        Some(the_run_ends(driver, home, said, came))
    }

    /// A FAILED COMMAND WHOSE TRANSACTION HAS NO WORD OF ITS OUTCOME ENDS
    /// WITH THE STATUS THAT SAYS SO, WHATEVER THE FAILURE WAS. The
    /// command's plugin sends a transaction for it; the node has the push
    /// and ends the connection with no answer. The plugin is told that
    /// the outcome is not known and FAILS THE COMMAND IN ITS OWN WORDS.
    /// The run ends with the status of an outcome that is not known and
    /// says so on its error stream; no block is said or written down.
    /// Pushed once.
    /// THE FAULTS: a transaction with no word of its outcome not counted
    /// (the plain failure's status, and nothing said); and the status
    /// looked for only where the command ended at the hold.
    #[tokio::test]
    async fn a_failed_command_whose_transactions_outcome_is_not_known_ends_with_the_status_for_it()
    {
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_pushes_go(&[Push::Held]);
        let (mut driver, home, mut played, said) =
            a_run_at_a_socket("unknown", SignIn::Gives, &takes).await;
        let does = PAYS_ONCE | THEN_FAILS;
        let run = a_run_of(&mut driver, &home, &mut played, &said, does).await;
        let failed = Err(NOT_PLACED.to_string());
        let failed = ended(failed, Some(status::NOT_KNOWN), &[NO_WORD_OF_ONE], 0);
        assert_eq!((run, pushes(&played.lines)), (failed, 1));
    }

    /// WHERE ONE WAS APPLIED AND ANOTHER'S OUTCOME IS NOT KNOWN, THE STATUS
    /// IS THE APPLIED ONE'S AND THE WORDS SAY BOTH. One of shop's
    /// subscriptions came to nothing a moment ago. The command's plugin
    /// subscribes (held) and sends two transactions for the command, one
    /// after the other: the node applies the first, and ends the
    /// connection of the second with no answer. The plugin says nothing
    /// more, nothing is owed, and the command ends at the hold: its words
    /// say that ONE OF THE TWO it sent was applied AND that an outcome is
    /// not known; the run says the block, with how many of the two were
    /// applied, writes the block down, and ends with the applied status.
    /// THE UNKNOWN OUTCOME IS SAID ONCE: by the words, and not again in a
    /// line of the run's. Pushed twice.
    /// THE FAULTS: the unknown outcome put before the applied one (its
    /// status); the unknown outcome left out of the words where one was
    /// applied; "the transaction" said where two went; and the unknown
    /// outcome said again by the run after the words said it.
    #[tokio::test]
    async fn a_failed_command_with_one_applied_and_one_unknown_ends_as_applied_and_says_both() {
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_pushes_go(&[Push::Applied, Push::Held]);
        let (mut driver, home, mut played, said) =
            a_run_at_a_socket("both", SignIn::Gives, &takes).await;
        driver.sub_failed("shop");
        let does = PAYS_TWICE | SUBSCRIBES;
        let run = a_run_of(&mut driver, &home, &mut played, &said, does).await;
        let mut words = told_not_live("shop");
        words.push_str(" Of the 2 transactions this command sent, 1 was applied.");
        words.push_str(" The outcome of a transaction sent while this command ran is not known: look before sending it again.");
        let said = ["applied in block 70: of the 2 transactions this command sent, 1 was applied (the newest in this block)"];
        let failed = ended(Err(words), Some(status::APPLIED), &said, 70);
        assert_eq!((run, pushes(&played.lines)), (failed, 2));
    }

    /// A TRANSACTION A PLUGIN SENT OF ITS OWN ACCORD WHILE THE COMMAND RAN
    /// COUNTS, AND THE WORDS SAY WHOSE IT WAS. "Background transactions"
    /// is on for shop, and one of shop's subscriptions came to nothing a
    /// moment ago. Asked by the command, shop's plugin subscribes (held)
    /// and sends a transaction THAT SERVES NO REQUEST, in the background;
    /// the node applies it, and the person is told as of every such one.
    /// The plugin says nothing more and the command ends at the hold. NO
    /// TRANSACTION WAS SENT FOR THE COMMAND'S REQUEST, and one was applied
    /// while it ran: the run ends with the applied status, its block is
    /// said and written down, and both the command's words and the run's
    /// line say that shop sent it of its own accord. Neither calls it the
    /// command's. Pushed once.
    /// THE FAULTS: a transaction counted by its root alone (the plain
    /// failure's status, no block said or written, no sentence); and one
    /// sent of a plugin's own accord said in the words of the command's
    /// own.
    #[tokio::test]
    async fn a_failed_command_during_which_a_plugin_sent_one_of_its_own_accord_says_whose_it_was() {
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_pushes_go(&[Push::Applied]);
        let (mut driver, home, mut played, said) =
            a_run_at_a_socket("own-accord", SignIn::Gives, &takes).await;
        shop_may_send_in_the_background(&driver);
        driver.sub_failed("shop");
        let does = OF_ITS_OWN_ACCORD | SUBSCRIBES;
        let run = a_run_of(&mut driver, &home, &mut played, &said, does).await;
        let mut words = told_not_live("shop");
        words.push_str(
            " A transaction shop sent of its own accord while this command ran was applied.",
        );
        let said = [TOLD_OF_THE_RENT, SHOPS_OWN_IN_70];
        let failed = ended(Err(words), Some(status::APPLIED), &said, 70);
        assert_eq!((run, pushes(&played.lines)), (failed, 1));
    }

    /// A COMMAND THAT IS ANSWERED DOES NOT FAIL, WHATEVER A PLUGIN SENT OF
    /// ITS OWN ACCORD. The same, with nothing held: shop's plugin sends
    /// one in the background, the node applies it, and the plugin answers
    /// the command. The run does not fail; the block is said, as shop's
    /// own, and written down.
    /// THE FAULT: a run given a failed run's status for what is known of
    /// its transactions, though its command was answered.
    #[tokio::test]
    async fn a_command_that_is_answered_does_not_fail_whatever_a_plugin_sent_of_its_own_accord() {
        let takes = Takes::of(&[GIVEN]);
        takes.the_next_pushes_go(&[Push::Applied]);
        let (mut driver, home, mut played, said) =
            a_run_at_a_socket("own-answered", SignIn::Gives, &takes).await;
        shop_may_send_in_the_background(&driver);
        let does = OF_ITS_OWN_ACCORD | THEN_ANSWERS;
        let run = a_run_of(&mut driver, &home, &mut played, &said, does).await;
        let said = [TOLD_OF_THE_RENT, SHOPS_OWN_IN_70];
        let answered = ended(Ok("null".to_string()), None, &said, 70);
        assert_eq!((run, pushes(&played.lines)), (answered, 1));
    }

    /// A TRANSACTION THE NODE DID NOT TRY, AND FOR WHICH THE SIGN-IN COULD
    /// NOT BE RENEWED, IS KNOWN NOT TO BE APPLIED. The node no longer takes
    /// the session's token: it does not try the command's transaction, for
    /// want of a session. The host signs in again, and the node fails that
    /// sign-in: the plugin is told that the transaction was not tried, and
    /// fails the command. The run ends with THE PLAIN FAILURE'S STATUS and
    /// says nothing of a transaction: its outcome is known. Pushed once,
    /// one sign-in.
    /// THE FAULT: the end of a transaction on this road not told to the
    /// record: it stays "pushed and not answered", and the run ends with
    /// the status of an outcome that is not known.
    #[tokio::test]
    async fn a_failed_command_whose_transaction_the_node_never_tried_ends_with_the_plain_status() {
        let takes = Takes::of(&[]);
        let (mut driver, home, mut played, said) =
            a_run_at_a_socket("not-tried", SignIn::Fails, &takes).await;
        let does = PAYS_ONCE | THEN_FAILS;
        let run = a_run_of(&mut driver, &home, &mut played, &said, does).await;
        let failed = ended(Err(NOT_PLACED.to_string()), Some(status::FAILED), &[], 0);
        assert_eq!(
            (run, pushes(&played.lines), count(&played.lines, LOGIN_LINE)),
            (failed, 1, 1)
        );
    }

    /// WHAT A SESSION'S LINE SAYS OF THE TRANSACTIONS THAT WERE SENT WHILE
    /// ITS CALL RAN, AND OF NO OTHER. Five `call` lines of one session,
    /// each carried out as `psicl session` carries one out
    /// (`crate::reflect::session_line`):
    ///   1. the plugin sends a transaction for the call, it is applied,
    ///      and the plugin answers: an `ok` line, WITH NOTHING ADDED;
    ///   2. the plugin fails the call and sends nothing: `error` alone.
    ///      THE TRANSACTION OF LINE 1 WAS APPLIED BEFORE THIS CALL BEGAN,
    ///      and nothing is said of it here;
    ///   3. one is sent and applied, and the plugin fails the call:
    ///      `"transaction":"applied"` and its block beside `error`;
    ///   4. one is sent, the node ends its connection with no answer, and
    ///      the plugin fails the call: `"transaction":"unknown-outcome"`;
    ///   5. two are sent, the first applied and the second with no word:
    ///      `"transaction":"applied"` and the block.
    /// Pushed five times.
    /// THE FAULTS: the record not begun anew at a `call` line, and the
    /// driver's own last applied block taken for the call's, whenever it
    /// was applied (lines 2 and 4 say `applied`); the members left out;
    /// members added to an `ok` line.
    #[tokio::test]
    async fn a_sessions_error_line_says_what_is_known_of_the_transactions_sent_while_its_call_ran()
    {
        let takes = Takes::of(&[GIVEN]);
        let applied = Push::Applied;
        takes.the_next_pushes_go(&[applied, applied, Push::Held, applied, Push::Held]);
        let (mut driver, _home, mut played, _said) =
            a_run_at_a_socket("lines", SignIn::Gives, &takes).await;
        let plugin = crate::reflect::tests::plugin_of("shop");
        let mut answered = Vec::new();
        for does in [
            PAYS_ONCE | THEN_ANSWERS,
            THEN_FAILS,
            PAYS_ONCE | THEN_FAILS,
            PAYS_ONCE | THEN_FAILS,
            PAYS_TWICE | THEN_FAILS,
        ] {
            let line = format!(r#"call other {{"x":{does}}}"#);
            let mut events = std::collections::VecDeque::new();
            let carried_out =
                crate::reflect::session_line(&mut driver, &plugin, &line, &mut events);
            let lines = with_no_word_of_what_the_node_holds(&mut played.held, carried_out).await;
            answered.push(lines.unwrap_or_default().join("\n"));
        }
        let error = |members: &str| format!(r#"{{"error":"{NOT_PLACED}"{members}}}"#);
        let applied = r#","transaction":"applied","block":70"#;
        assert_eq!(
            (answered, pushes(&played.lines)),
            (
                vec![
                    r#"{"ok":null}"#.to_string(),
                    error(""),
                    error(applied),
                    error(r#","transaction":"unknown-outcome""#),
                    error(applied)
                ],
                5
            )
        );
    }

    /// A SUBSCRIPTION THAT WAITS FOR A SIGN-IN THAT IS BEING MADE IS WAITED
    /// FOR, AND NO LONGER WHEN THAT SIGN-IN HAS ENDED WITH NO TOKEN. With
    /// the key locked the node closed the event socket's connection for
    /// the token: shop's subscription is over, its plugin's next one is
    /// held, and the socket rests. Then the key is opened, and bank's
    /// plugin subscribes: that subscription moves the socket, and a
    /// sign-in is being made, of which the socket's next connection
    /// comes. The command asks shop's plugin, which does not answer it.
    /// THE COMMAND WAITS: the node has the sign-in. The node fails it: the
    /// socket rests again, bank's subscription is over and its plugin's
    /// next one is held. Nothing is on its way: the command ends in the
    /// fixed words, WHICH NAME SHOP ALONE: bank's held subscription is
    /// not of the app the command was sent to, and was not made for it.
    /// One sign-in was asked of the node.
    /// THE FAULTS: the sign-in not looked at: a socket that rests is
    /// taken for one that brings nothing, and the command ends as "not
    /// live" while the sign-in a subscription waits for is at the node;
    /// and every app that has a held call named: the words name bank too.
    #[tokio::test]
    async fn a_command_waits_for_the_sign_in_a_subscription_waits_for_and_ends_when_that_fails() {
        use crate::reflect::tests::{keeps_up, Answers};
        let takes = Takes::of(&[GIVEN]);
        let (mut driver, plugin, _home, mut played, node) =
            a_session_before_its_socket("m-sign-in", true, SignIn::Held, &takes).await;
        driver.stand_in("shop");
        subscribes(&mut driver, &plugin, "shop", 1);
        told(&mut driver, &plugin, 1, 1, &played, &node, (0, 0)).await;
        // (Shop's plugin keeps its subscription up: it asks again at once.)
        subscribes(&mut driver, &plugin, "shop", 2);
        let rested = (rests(&driver), driver.held.len());
        driver.vault.unlock("alice", "a passphrase").unwrap();
        let bank = keeps_up("{ accounts }", Answers::WhenLive);
        driver.broker.add_plugin("bank", Box::new(bank));
        driver.broker.notify("bank", "poke", vec![]);
        driver.settle();
        let fails = Some(the_node_is_stopping());
        let (waited, ended) =
            a_command_across_a_held_request(&mut driver, &mut played, "shop", fails).await;
        assert_eq!(
            (
                rested,
                waited,
                ended,
                count(&played.lines, LOGIN_LINE),
                driver.held.len()
            ),
            ((true, 1), true, Some(Err(told_not_live("shop"))), 1, 2)
        );
    }

    /// A SUBSCRIPTION FOR WHICH THE NODE IS STILL ASKED HOW ITS SERVICE
    /// TAKES A QUERY IS WAITED FOR, AND NO LONGER WHEN THAT REQUEST HAS
    /// FAILED. One of shop's subscriptions is held. Bank's plugin
    /// subscribes in GraphQL text: how bank takes a query is not known,
    /// and the node is asked. The command asks shop's plugin, which does
    /// not answer it. THE COMMAND WAITS: the node has that request. The
    /// node ends the connection with no answer: the request failed,
    /// bank's subscription came to nothing, and its plugin's next one is
    /// held. Nothing is on its way: the command ends in the fixed words,
    /// which name shop alone. The door was asked once.
    /// THE FAULT: a subscription that the socket was not given yet taken
    /// for one nothing is owed: the command ends as "not live" while the
    /// node is asked for it.
    #[tokio::test]
    async fn a_command_waits_while_a_subscriptions_door_is_asked_and_ends_when_that_fails() {
        use crate::driver::tests::a_text_subscription_to;
        use crate::reflect::tests::{keeps_up_as, Answers};
        let takes = Takes::of(&[OLD, GIVEN]);
        takes.the_next_doors_go(&[Then::Held]);
        let (mut driver, plugin, _home, mut played) =
            a_session_at_its_node("m-door", false, SignIn::Gives, &takes, true).await;
        driver.stand_in("shop");
        driver.sub_failed("shop");
        subscribes(&mut driver, &plugin, "shop", 1);
        let bank = keeps_up_as(a_text_subscription_to, "{ accounts }", Answers::WhenLive);
        driver.broker.add_plugin("bank", Box::new(bank));
        driver.broker.notify("bank", "poke", vec![]);
        driver.settle();
        let (waited, ended) =
            a_command_across_a_held_request(&mut driver, &mut played, "shop", None).await;
        assert_eq!(
            (
                waited,
                ended,
                count(&played.lines, DOOR_LINE),
                driver.held.len()
            ),
            (true, Some(Err(told_not_live("shop"))), 1, 2)
        );
    }
}
