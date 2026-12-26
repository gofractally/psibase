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
//! A RENEWAL IS NO PERSON'S SIGN-IN. The home's session file keeps the
//! number of the sign-in a person made ([`crate::config::Session::sign_in`]);
//! a renewal writes the new token and leaves the number, so no terminal of
//! the home takes it for somebody signing in again
//! ([`Driver::look_at_session`]), and a broker process goes on taking the
//! terminals that come to it (its settings name which sign-in it is, never
//! the token).

use super::{told_the_plugin, Driver, Msg};
use crate::config::{Home, Session, WhichSignIn};
use crate::node::{Node, QueryRefused};
use crate::vaultd::VaultClient;
use anyhow::{anyhow, Result};
use psibase::AccountNumber;
use psibase_broker::broker::{Broker, HostCall};
use psibase_client_plugin::{failure, kind};
use std::collections::HashSet;

/// What the renewal keeps between its steps.
#[derive(Default)]
pub(super) struct Renewal {
    /// A sign-in is being made, on a thread of its own: the reads that
    /// wait for it, each to be sent again when it has its answer. None: no
    /// sign-in is being made.
    waiting: Option<Vec<HostCall>>,
    /// The reads that were sent again after a renewal, by the broker's
    /// number of the call. Each is sent again ONCE: what the node answers
    /// that one is the plugin's answer, whatever it is.
    again: HashSet<u64>,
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
    /// plugin has it, in the host's words ([`told_the_plugin`]). REFUSED
    /// BECAUSE OF THE SIGN-IN (401, 403: [`QueryRefused::of_the_sign_in`]):
    /// the sign-in is renewed and the read sent again
    /// ([`Driver::not_taken`]), unless this read was sent again already:
    /// then the plugin is told, and no second sign-in is made for it.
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
        if again || !of_the_sign_in {
            return self.done(call.id, result.map_err(told_the_plugin));
        }
        self.not_taken(call, carried);
    }

    /// THE NODE DID NOT TAKE THE TOKEN a read went with (`carried`).
    ///
    /// In this order:
    ///
    /// 1. The home's session file is looked at, as before a transaction
    ///    reaches the key: for a session another process ended nothing is
    ///    signed ([`Driver::look_at_session`]).
    /// 2. This client holds ANOTHER token by now than the read carried: a
    ///    renewal came between (this process's, or another terminal's,
    ///    which the look just took). The read is sent again with that one,
    ///    and no sign-in is made.
    /// 3. A sign-in is being made: the read waits for it with the others.
    /// 4. Nobody is signed in (the token was a guest's, or there was none),
    ///    or the session names no key: there is nothing to renew.
    /// 5. The key is locked: nothing is signed and nobody is asked; the
    ///    terminals lead to the sign-in ([`Driver::sign_in_ended`]).
    /// 6. Otherwise the sign-in is made, on a thread of its own, and its
    ///    answer comes as a message ([`Driver::renewed`]).
    fn not_taken(&mut self, call: HostCall, carried: Option<String>) {
        if self.look_at_session() {
            return self.done(call.id, Err(not_taken()));
        }
        if self.node.token.is_some() && self.node.token != carried {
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
        let (mut node, vault, tx, account, chain, home) = (
            self.node.clone(),
            self.vault.clone(),
            self.tx.clone(),
            self.user.clone(),
            self.chain.clone(),
            self.home.clone(),
        );
        // (The sign-in is made as nobody: the token the node no longer takes is not sent with it.)
        node.token = None;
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
    ///   again, once;
    /// - refused: each plugin is told that the account's key was replaced
    ///   ([`super::KEY_WAS_REPLACED`]), which leads the terminals to the
    ///   sign-in ([`Driver::done`]);
    /// - not made: each plugin is told that the network no longer takes
    ///   the sign-in. Nothing is kept: the next refused read tries again.
    pub(super) fn renewed(&mut self, outcome: Renewed) {
        let waiting = self.renewal.waiting.take().unwrap_or_default();
        match outcome {
            Renewed::Token(token) => {
                self.node.token = Some(token);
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
    /// client holds now. ONCE: its number is kept, and what the node
    /// answers it is the plugin's answer ([`Driver::read_answered`]).
    fn send_again(&mut self, call: HostCall) {
        self.renewal.again.insert(call.id);
        self.host_call(call);
    }

    /// THE NETWORK NO LONGER TAKES THIS SESSION'S SIGN-IN, AND IT CANNOT BE
    /// RENEWED HERE (the key is locked): said to every terminal, and to
    /// those that come. Each says so and brings up its sign-in screen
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
        a_driver, alice_can_sign, asks_host, has_a_locked_key, the_users_record, OwnHome,
    };
    use crate::node::tests::{a_signing_head, head_answer, node_playing, HEAD_LINE};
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

    /// A NODE THAT NO LONGER TAKES THE TOKEN ALICE'S SESSION BEGAN WITH.
    /// A read of shop it answers 401, "sign-in required", unless the read
    /// carries a token this node gave at a sign-in AND the node takes the
    /// tokens it gives (`takes`): then [`ANSWER`]. A sign-in it answers as
    /// `sign_in` says. A signer is given the head, alice's record
    /// (`record`) and the network's key checkers. Anything else: 404.
    async fn a_node_that_no_longer_takes_the_token(
        record: Vec<u8>,
        sign_in: SignIn,
        takes: bool,
    ) -> (Node, Lines) {
        let given = AtomicUsize::new(0);
        let (node, lines, _) = node_playing(move |line, request| {
            let carries_a_new_token = String::from_utf8_lossy(request)
                .to_ascii_lowercase()
                .contains("authorization: bearer alices-renewed-");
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
                            format!(
                                r#"{{"access_token":"alices-renewed-{n}","token_type":"bearer"}}"#
                            )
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
                match takes && carries_a_new_token {
                    true => ("200 OK", String::new(), ANSWER.to_vec()),
                    false => (
                        "401 Unauthorized",
                        String::new(),
                        b"sign-in required".to_vec(),
                    ),
                }
            } else {
                ("404 Not Found", String::new(), Vec::new())
            }
        })
        .await;
        (node, lines)
    }

    /// THE HOME'S SESSION FILE SAYS ALICE, signed in on the tests' network
    /// with her key `alice`: by the sign-in `number`, with `token`.
    /// Written as every writer writes it ([`Session::save`]).
    fn the_home_says(home: &OwnHome, token: &str, number: u64) {
        Session {
            api: Some("http://psibase.localhost:1/".to_string()),
            chain: Some("c0ffee".to_string()),
            user: Some("alice".to_string()),
            token: Some(token.to_string()),
            key: Some("alice".to_string()),
            sign_in: Some(number),
            ..Session::default()
        }
        .save(&Home(home.0.clone()))
        .unwrap();
    }

    /// ALICE'S SESSION, as a process somebody sits at has it, on a node
    /// that no longer takes its token: the home's file says alice, by her
    /// sign-in 4, with the token [`OLD`]; the driver noted that, and its
    /// node client holds the token; her key `alice` is in a vault of the
    /// test's own, open (`locked`: locked). With shop's plugin.
    async fn alices_session(
        name: &str,
        locked: bool,
        sign_in: SignIn,
        takes: bool,
    ) -> (Driver, Fake, OwnHome, Lines) {
        // (A home of this test's own, named apart from every other test's.)
        let (mut driver, plugin, home) = a_driver(&format!("renewal-{name}"), false);
        match locked {
            true => has_a_locked_key(&mut driver, &home),
            false => alice_can_sign(&mut driver, &home),
        }
        let record = the_users_record(&driver);
        let (mut node, lines) = a_node_that_no_longer_takes_the_token(record, sign_in, takes).await;
        node.token = Some(OLD.to_string());
        driver.node = node;
        the_home_says(&home, OLD, 4);
        driver.note_session();
        (driver, plugin, home, lines)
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
        match plugin.replies(number).pop() {
            Some((how, said)) if how == ERROR => {
                Err(psio::from_pssz::<String>(&said).unwrap_or_default())
            }
            Some((_, said)) => Ok(said),
            None => Err("no answer".to_string()),
        }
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
                driver.node.token.clone(),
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
    /// told that the network no longer takes the sign-in, and no second
    /// sign-in is made for that read. THE FAULT: a read that is renewed
    /// for and sent again as often as it is refused.
    #[tokio::test]
    async fn a_read_refused_again_after_the_renewal_is_told_and_not_renewed_for_twice() {
        let (mut driver, plugin, _home, lines) =
            alices_session("not-twice", false, SignIn::Gives, false).await;
        reads(&mut driver, &plugin, 1, "query");
        let told = answered(&mut driver, &plugin, 1).await;
        assert_eq!(
            (told, count(&lines, LOGIN_LINE), count(&lines, READ_LINE)),
            (Err(NOT_TAKEN.to_string()), 1, 2)
        );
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
                driver.node.token.clone(),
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
                driver.node.token.as_deref()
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
        driver.node.token = Some(OLD.to_string());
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
            (over, driver.session_moved(), driver.node.token.as_deref()),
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
                driver.node.token.clone(),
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
}
