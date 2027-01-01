//! A send to somebody on ANOTHER network, finished by psicl itself
//! (gofractally/psibase#2449).
//!
//! The sender carries their own transfer: after the send on the network
//! it leaves (HERE), the same person, as their own account on the network
//! it is for (THERE), receives it there. One psicl does both in one run,
//! with a session for each network ([`crate::networks`]), a driver for
//! each, and the bridge's own client plugin on each:
//!
//! ```text
//! here:   bridge.send_to                 (the one-line `psicl send`; a view sends by itself)
//! there:  bridge.follows                 how far that network has followed this one
//! here:   bridge.export                  the transfer, with what shows it was sent (a few seconds after the send)
//! there:  bridge.receive_given           one transaction, as the person's account there
//! here:   bridge.arrived                 this device notes it
//! ```
//!
//! WHAT AUTHORISES THE CALLS THERE. Not a plugin and not a view: none has
//! a call that reaches another network. The person does, through psicl:
//! they typed a send to an address on that network (to `psicl send`, or
//! into the bridge's view, which then asks the client to `carry`), and
//! psicl itself asked them once for that network, naming its address and
//! the name it has confirmed ([`crate::networks::SentTo`] is the record of
//! the yes). And THERE, psicl calls only that network's own `bridge`
//! plugin (fetched from that network's site), and only `follows` and
//! `receive_given`; the network sent from, the number and the proof are
//! psicl's own (read from the plugin here), never a view's word. A
//! transaction there that crosses apps is not approved by this.
//!
//! NO SILENT FALLBACK. Nobody signed in there: nothing is tried there,
//! and the person is told so, with the link somebody with an account
//! there can open.

use crate::apps::{Apps, NodeArgs};
use crate::config::{Home, Session};
use crate::driver::renewal::{last_sign_in, EndedInTheSignIn, LastSignIn};
use crate::driver::{Driver, Known, Unattended};
use crate::networks::{self, Place, SentTo};
use crate::reflect;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

/// The app whose plugin sends and receives between networks, on every network.
pub const BRIDGE: &str = "bridge";
/// The host of a network that says which network it is: `relay.<address>`, asked by the bridge's plugin.
const RELAY: &str = "relay";
const WALLET: &str = "tokens";

/// THE RULE FOR THE SOURCE where a terminal is signed in on more than one
/// network: `false`, the home's own session is the source unless `--from`
/// names another; `true`, `--from` must be given.
pub const FROM_IS_REQUIRED_WITH_SEVERAL: bool = false;

/// How long the network sent from is given to be able to show the send:
/// asked every two seconds.
const SHOWN_WITHIN: Duration = Duration::from_secs(60);

/// What a driver for a network is made with, besides its session.
#[derive(Clone)]
pub struct Setup {
    pub home: Home,
    pub dev: HashMap<String, PathBuf>,
    pub local: bool,
    /// THE HOLDER OF THE HOME'S OWN SESSION, where a living session of the
    /// home opens the sides (a carry: [`home_side`]): the side on the
    /// home's own network is reached with it ([`Side::args`]). None: a
    /// run of its own, which has only what the sessions' files say.
    pub own: Option<crate::node::Held>,
}

/// One network in this run: the session there, its driver, the bridge's
/// plugin under it.
pub struct Side {
    pub place: Place,
    pub driver: Driver,
    bridge: reflect::Plugin,
}

impl Side {
    /// `approve`: what the plugins there submit that crosses apps is
    /// signed without the question (the person said yes to this send).
    pub async fn open(setup: &Setup, place: &Place, approve: bool) -> Result<Side> {
        Side::open_saying(setup, place, approve, false).await
    }

    /// `details`: the driver's own lines about a transaction are printed too.
    pub async fn open_saying(
        setup: &Setup,
        place: &Place,
        approve: bool,
        details: bool,
    ) -> Result<Side> {
        let driver = Side::session(setup, place, approve, details).await?;
        Side::with_the_bridge(place, driver)
    }

    /// THE SIDE OF A SESSION'S DRIVER ([`Side::session`]), with the
    /// bridge's plugin under it. THAT PLUGIN IS ASKED FOR HERE: the first
    /// request a side makes, and the one its driver signs in at where the
    /// node no longer takes the session's token.
    fn with_the_bridge(place: &Place, mut driver: Driver) -> Result<Side> {
        let bridge = reflect::Plugin::start(&mut driver, BRIDGE)?;
        Ok(Side {
            place: place.clone(),
            driver,
            bridge,
        })
    }

    /// THE SESSION AT `place` AS A SIDE BEGINS WITH IT, before the bridge's
    /// plugin is asked for: its driver ([`Side::driver`]), reached as
    /// [`Side::args`] says, at a terminal nobody sits at (`approve`,
    /// `details`: as [`Side::open_saying`] has them). (The node is asked
    /// which network it is only where the session's file does not say.)
    ///
    /// IT BEGINS WITH THE TOKEN ITS SESSION'S FILE SAYS, AND NOTHING IS
    /// SIGNED FOR IT HERE, whichever session it is. Where its node no
    /// longer takes that token, the driver signs in again by the road
    /// every session has, at the request the node refuses for the sign-in
    /// (`driver/renewal.rs`; the first a side makes is the one for the
    /// bridge's plugin), and the token is kept in the session's own file.
    /// A session whose file says no token makes its requests with none,
    /// and no sign-in is made for it: `psicl login` is what signs in.
    pub(crate) async fn session(
        setup: &Setup,
        place: &Place,
        approve: bool,
        details: bool,
    ) -> Result<Driver> {
        let args = Side::args(setup, place)?;
        let node = args.node()?;
        let chain = match &place.session.chain {
            Some(chain) => chain.clone(),
            None => node.chain_id().await?,
        };
        let mut driver = Side::driver(setup, place, args, node, &chain)?;
        driver.terminal(0).unattended = Some(Unattended { approve });
        driver.terminal(0).quiet = !details;
        Ok(driver)
    }

    /// THE DRIVER OF THE SESSION AT `place`, as it is before anything is
    /// sent with it: for the account and with the key that session names,
    /// on the network `chain`, at `node` (reached with `args`). A SESSION
    /// BESIDE THE HOME'S OWN IS SAID TO BE ONE
    /// ([`Driver::session_beside`]): what is kept of its sign-in is kept
    /// in its own network's file, and the home's own session file is none
    /// of its. The session on the home's own network is the home's own,
    /// and nothing is said of it.
    pub(crate) fn driver(
        setup: &Setup,
        place: &Place,
        args: NodeArgs,
        node: crate::node::Node,
        chain: &str,
    ) -> Result<Driver> {
        let apps = Apps::at(
            crate::wasm::engine()?,
            setup.dev.clone(),
            args,
            setup.home.clone(),
        );
        let mut driver = Driver::new(
            apps,
            node,
            setup.home.clone(),
            place.user(),
            chain,
            place.session.key.clone(),
        );
        if !place.home {
            driver.session_beside(&place.address);
        }
        Ok(driver)
    }

    /// What the node of `place` is reached with. THE HOME'S OWN NETWORK IS
    /// REACHED WITH THE HOME'S OWN HOLDER where the sides are opened by a
    /// living session of the home ([`Setup::own`]): what the side sends
    /// there is the token that session holds when it sends, and a renewal
    /// made while the sides are open, by either driver, is what both send
    /// from then on. No copy of the token is made for the side. Every
    /// other place has a holder of its own, with the token its session's
    /// file says.
    pub(crate) fn args(setup: &Setup, place: &Place) -> Result<NodeArgs> {
        let session = &place.session;
        let token = match (place.home, &setup.own) {
            (true, Some(own)) => own.clone(),
            _ => crate::node::Held::of(session.token.clone()),
        };
        Ok(NodeArgs {
            api: session.api.clone().ok_or_else(|| anyhow!("no node"))?,
            proxy: session.proxy.clone(),
            ca: session.ca.clone(),
            local: setup.local,
            token,
        })
    }

    /// A call of the bridge's plugin there: its answer, or its refusal as it said it.
    pub async fn call(
        &mut self,
        method: &str,
        arguments: Value,
    ) -> std::result::Result<Value, String> {
        let answer = self
            .bridge
            .call(
                &mut self.driver,
                method,
                &arguments.to_string(),
                &mut VecDeque::new(),
            )
            .await
            .map_err(|error| format!("{error:#}"))?;
        serde_json::from_str(&answer).map_err(|_| format!("{method} answered what is not JSON"))
    }
}

/// Whether a refusal is of the kind `kind` (`not-ready: …`), wherever in
/// the sentence the module that passed it on left it.
pub fn is_kind(refusal: &str, kind: &str) -> bool {
    refusal.starts_with(&format!("{kind}: ")) || refusal.contains(&format!(" {kind}: "))
}

/// A refusal as a person reads it: without the kinds in front
/// (`chain: `, `not-ready: `), which are for programs.
pub fn words(refusal: &str) -> &str {
    let mut text = refusal.trim();
    while let Some((first, rest)) = text.split_once(": ") {
        if first.is_empty() || !first.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
            break;
        }
        text = rest.trim_start();
    }
    text
}

/// The wallet asks the person something before a send
/// (`needs-user: tokens <id>: <sentence>`): the request's id and the sentence.
pub fn wallet_asks(refusal: &str) -> Option<(String, String)> {
    let marker = format!("needs-user: {WALLET} ");
    let rest = &refusal[refusal.rfind(&marker)? + marker.len()..];
    let (id, sentence) = rest.split_once(": ")?;
    (!id.is_empty() && !id.contains(' ')).then(|| (id.to_string(), sentence.trim().to_string()))
}

/// What opens a transfer on the network it is for: for somebody with an
/// account there. An app is used in Home, never at its own address: the
/// link is the bridge's place in that network's Home.
pub fn link(network: &str, from_chain: &str, seq: u64, body: &str) -> String {
    format!("https://home.{network}/@{BRIDGE}/receive?from={from_chain}&n={seq}&body={body}")
}

/// A network as a person is shown it: its address, and beside it the
/// name it has confirmed on the network sent from (as the web page does).
pub fn named(network: &str, seen: &Value) -> String {
    let name = seen["name"].as_str().unwrap_or_default();
    let mut text = match name.is_empty() {
        true => format!("{network} (its name is not confirmed here yet)"),
        false => format!("{network}, which calls itself \"{name}\""),
    };
    if seen["same_name"].as_bool() == Some(true) {
        text.push_str(" (another network known here uses the same name: check the address)");
    }
    text
}

/// How the key of the account THERE is opened where the vault has it
/// locked: a passphrase given beforehand, the ones psicl keeps for the
/// key, and (at a terminal of this process's own) the person's.
pub struct Unlock {
    pub given: Option<String>,
    pub kept: Vec<String>,
    pub prompt: bool,
}

impl Unlock {
    /// For a process that sits at the terminal itself.
    pub fn own(home: &Home, key: &str) -> Unlock {
        use std::io::IsTerminal;
        let given = std::env::var("PSICL_PASSPHRASE").ok();
        let kept = if given.is_none() {
            crate::keep::Keep::locate(home).kept(key)
        } else {
            Vec::new()
        };
        Unlock {
            given,
            kept,
            prompt: std::io::stdin().is_terminal(),
        }
    }

    fn open(&self, home: &Home, key: &str) -> bool {
        let vault = crate::vaultd::VaultClient::new(home);
        if vault.is_unlocked(key) {
            return true;
        }
        if let Some(given) = &self.given {
            return vault.unlock(key, given).is_ok();
        }
        if crate::keep::unlock_with(&vault, key, &self.kept) {
            return true;
        }
        // (A locked vault: its password is asked of the person here, as the key's passphrase is below.)
        if self.prompt
            && vault.status().is_ok_and(|status| status.locked)
            && crate::unlock_vault_here(&vault).is_ok()
            && crate::keep::unlock_with(&vault, key, &self.kept)
        {
            return true;
        }
        self.prompt
            && rpassword::prompt_password(format!("The passphrase of the key `{key}`: "))
                .is_ok_and(|passphrase| vault.unlock(key, &passphrase).is_ok())
    }
}

/// What became of finishing a transfer on the network it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub arrived: bool,
    /// NOBODY IS SIGNED IN ON THAT NETWORK IN THIS HOME ([`not_signed_in`]):
    /// nothing was tried there, and `more` holds the link somebody with an
    /// account there opens. No other end has this.
    pub nobody_signed_in: bool,
    /// One line for the person: "Arrived on closed.localhost:8843.", or
    /// why not, or that it is not known whether it was received.
    pub text: String,
    /// What finishes it otherwise: the link, the commands. For a
    /// terminal's own lines; a view has the link in its own list.
    pub more: Vec<String>,
    /// For `--details`: the refusal as the module said it.
    pub details: Vec<String>,
    /// HOW THE SIGN-INS STAND that this terminal made, while this ran, for
    /// the session on the network the transfer is for ([`LastSignIn`]):
    /// said by the holder of that side's token when this ended
    /// ([`finish`]), for a session beside the home's own. None where no
    /// side was begun there. What a carry's record is counted by
    /// ([`event`]).
    pub sign_in: LastSignIn,
}

impl Finished {
    /// WHETHER A `psicl send` CAME TO ITS END WITH THIS: the transfer
    /// arrived; or it waits there AS THE PERSON WAS TOLD BEFORE THEY SAID
    /// YES (`told_it_waits`: nobody was signed in on that network then),
    /// with the link somebody with an account there opens. Every other end
    /// comes after "Sent …" with the transfer not delivered, and is a
    /// failed run's: also where nobody is signed in there and no link could
    /// be made ([`not_asked`]).
    fn ends_the_send(&self, told_it_waits: bool) -> bool {
        self.arrived || (told_it_waits && self.nobody_signed_in)
    }
}

fn waits(text: String, network: &str, link: &str, details: Vec<String>) -> Finished {
    let more = vec![
        format!("It arrives when somebody with an account on {network} opens:"),
        format!("  {link}"),
    ];
    Finished {
        arrived: false,
        nobody_signed_in: false,
        text,
        more,
        details,
        sign_in: LastSignIn::None,
    }
}

/// THE NETWORK SENT FROM COULD NOT BE ASKED WHAT IT IS (`answer`: what its
/// plugin's `this_chain` came to), so no link can be made and nothing is
/// tried on the other network: said, with no line under it.
fn not_asked(answer: String) -> Finished {
    Finished {
        arrived: false,
        nobody_signed_in: false,
        text: "It was sent. This network could not be asked what it is, so it was not finished from here.".to_string(),
        more: Vec::new(),
        details: vec![answer],
        sign_in: LastSignIn::None,
    }
}

/// WHAT IS SAID OF A DELIVERY WHOSE CALL ON THE NETWORK IT IS FOR WAS
/// REFUSED ([`refused_there`]), each in its own case. `{network}`: that
/// network's address. `{words}`: the refusal as a person reads it
/// ([`words`]).
///   - It was not received there, and why.
const NOT_RECEIVED_THERE: &str = "It was not received on {network}: {words}";
///   - It may have been received: said in place of "not received".
const NOT_KNOWN_THERE: &str = "It is not known whether it was received on {network}: look there.";
///   - And what stands before the link under that line, where every other
///     line of a delivery that did not finish has "It arrives when …"
///     ([`waits`]): this one may have arrived.
const IF_IT_WAS_NOT: &str =
    "If it was not received, it arrives when somebody with an account on {network} opens:";
///   - The call there ended with no answer.
const NO_ANSWER_THERE: &str = "No answer came on {network}, so it waits there.";

/// WHAT IS SAID WHERE THIS TERMINAL COULD NOT SIGN IN FOR THE ACCOUNT'S
/// SESSION ON `{network}`: where the open of the side there ENDED IN THE
/// SIGN-IN ([`begun_there`]: whichever session it is, and whether a
/// sign-in was begun and came to nothing or none could be begun), and to
/// a carry that is asked for while the record of a sign-in that came to
/// nothing stands ([`asked`], [`LastSignIn::CameToNothing`]). One
/// sentence for every way it ends there.
const NOT_SIGNED_IN_THERE: &str =
    "This terminal has not been able to sign in on {network}, so it waits there.";

/// WHAT IS SAID WHERE THE SIDE ON `{network}` COULD NOT BE OPENED AND THE
/// OPEN DID NOT END IN THE SIGN-IN: its session could not be begun
/// ([`open_there`]), or its open failed otherwise ([`begun_there`]).
const NOT_REACHED_THERE: &str = "{network} could not be reached, so it waits there.";

/// THE DELIVERY'S CALL ON `network` WAS REFUSED (the bridge's
/// `receive_given` there), in the words `refusal`: what is said of it.
/// `known`: what is known, when the refusal comes, of the transactions
/// that were sent on that network while the delivery ran: the record of
/// the driver there ([`Driver::known`]).
///
/// THAT RECORD DECIDES whether "not received" is said, not the kind in the
/// refusal's words: a refusal of that call can come after a transaction was
/// pushed there, and the words are what the plugin passed on.
///   - It holds ONE THAT WAS APPLIED, OR AN OUTCOME THAT IS NOT KNOWN: the
///     transfer may have been received, and the line says that it is not
///     known ([`NOT_KNOWN_THERE`]); the link under it is for where it was
///     not ([`IF_IT_WAS_NOT`]). Whatever the refusal was, the end at the
///     hold too. The refusal's words are not in the line: they are for
///     `--details`. (Which transaction of that network was applied is not
///     looked at: nothing here rests on what the plugin there pushes.)
///   - It holds neither, and THE CALL ENDED AT THE HOLD (a refusal of the
///     kind `not-live`): no answer came there ([`NO_ANSWER_THERE`]), and
///     it arrives by the link ([`waits`]). The hold's words, which speak
///     of a run and of a command, are for `--details`.
///   - It holds neither, and the call was refused otherwise: it was not
///     received there, for the refusal's reason ([`NOT_RECEIVED_THERE`]),
///     and it arrives by the link.
fn refused_there(known: &Known, network: &str, link: &str, refusal: String) -> Finished {
    let nothing_open = known.applied.is_empty() && known.not_known == 0;
    let at_the_hold = is_kind(&refusal, psibase_client_plugin::kind::NOT_LIVE);
    let text = match (nothing_open, at_the_hold) {
        (false, _) => {
            return Finished {
                arrived: false,
                nobody_signed_in: false,
                text: NOT_KNOWN_THERE.replace("{network}", network),
                more: vec![
                    IF_IT_WAS_NOT.replace("{network}", network),
                    format!("  {link}"),
                ],
                details: vec![refusal],
                sign_in: LastSignIn::None,
            }
        }
        (true, true) => NO_ANSWER_THERE.replace("{network}", network),
        (true, false) => NOT_RECEIVED_THERE
            .replace("{network}", network)
            .replace("{words}", words(&refusal)),
    };
    waits(text, network, link, vec![refusal])
}

/// A CALL THE DELIVERY MAKES BEFORE ITS OWN ([`refused_before`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Before {
    /// `meet`, asked of the network it was sent from: where the other
    /// network is found from there.
    Meet,
    /// `follows`, asked of the network it is for: how far that network has
    /// followed the one it was sent from.
    Follows,
    /// `export`, asked of the network it was sent from: what shows that it
    /// was sent.
    Export,
}

/// What is said where a call of the delivery's ON THE NETWORK IT WAS SENT
/// FROM ended with no answer ([`refused_before`]). `{network}`: the address
/// of the network it is for.
const NO_ANSWER_HERE: &str = "No answer came on this network, so it waits on {network}.";

/// A CALL THE DELIVERY MAKES BEFORE ITS OWN WAS REFUSED (`call`), in the
/// words `refusal`: what is said of it. The delivery's own call was not
/// made: the transfer waits on `network`, and arrives by the link
/// ([`waits`]).
///   - THE CALL ENDED AT THE HOLD (a refusal of the kind `not-live`): no
///     answer came on the network that was asked ([`NO_ANSWER_HERE`];
///     [`NO_ANSWER_THERE`]). THE HOLD'S WORDS ARE NOT IN THE LINE: they
///     speak of a command and of a run, and say that a new run asks again.
///     Inside a send a new run is a second transfer, and a view began no
///     run. They are for `--details`, and for the developer's log where a
///     view asked.
///   - It was refused otherwise: what could not be done, and the refusal's
///     reason ([`words`]).
fn refused_before(call: Before, network: &str, link: &str, refusal: String) -> Finished {
    let at_the_hold = is_kind(&refusal, psibase_client_plugin::kind::NOT_LIVE);
    let text = match (call, at_the_hold) {
        (Before::Meet | Before::Export, true) => NO_ANSWER_HERE.replace("{network}", network),
        (Before::Follows, true) => NO_ANSWER_THERE.replace("{network}", network),
        (Before::Meet, false) => format!(
            "{network} could not be found from here: {}",
            words(&refusal)
        ),
        (Before::Follows, false) => format!(
            "{network} cannot hear from this network: {}",
            words(&refusal)
        ),
        (Before::Export, false) => format!(
            "This network could not show that it was sent: {}",
            words(&refusal)
        ),
    };
    waits(text, network, link, vec![refusal])
}

/// Nobody is signed in on `network` in this home: said plainly, nothing tried there.
pub fn not_signed_in(home: &Home, network: &str, link: &str) -> Finished {
    let mut finished = waits(
        format!("You are not signed in on {network} in this terminal, so it waits there."),
        network,
        link,
        Vec::new(),
    );
    finished.nobody_signed_in = true;
    finished.more.extend(
        networks::how_to_sign_in(home, network)
            .lines()
            .skip(1)
            .map(str::to_string),
    );
    finished
}

/// RECEIVES, on `network`, transfer `seq` sent from `here`, as the
/// person's account on `network`. `asked`: called once where the person
/// has not yet said yes to this for `network` (with the lines to show);
/// `false` ends it, nothing done there. `said`: a line of progress.
///
/// WITH IT, HOW THE SIGN-INS STAND that were made for the session there
/// while this ran ([`Finished::sign_in`]): asked of the holder of that
/// side's token when everything is over, whichever way it ended, by the
/// handle taken before the side made a request ([`begun_there`]).
pub async fn finish(
    setup: &Setup,
    here: &mut Side,
    network: &str,
    seq: u64,
    body: &str,
    unlock: &dyn Fn(&str) -> Unlock,
    asked: &mut dyn FnMut(Vec<String>) -> bool,
    said: &mut dyn FnMut(&str),
) -> Finished {
    let mut holder = None;
    let mut finished = finishing(
        setup,
        here,
        network,
        seq,
        body,
        unlock,
        asked,
        said,
        &mut holder,
    )
    .await;
    if let Some(holder) = &holder {
        finished.sign_in = last_sign_in(holder);
    }
    finished
}

/// THE SIDE ON THE NETWORK A TRANSFER IS FOR IS OPENED, for the session
/// `there`, at a terminal nobody sits at, where nothing that crosses apps
/// is approved: its session's driver ([`Side::session`], which signs
/// nothing), and then the side of it ([`begun_there`]). A session that
/// could not be begun is a network that could not be reached.
async fn open_there(
    setup: &Setup,
    there: &Place,
    network: &str,
    link: &str,
    holder: &mut Option<crate::node::Held>,
) -> std::result::Result<Side, Finished> {
    match Side::session(setup, there, false, false).await {
        Ok(driver) => begun_there(there, driver, network, link, holder),
        Err(error) => Err(waits(
            NOT_REACHED_THERE.replace("{network}", network),
            network,
            link,
            vec![format!("{error:#}")],
        )),
    }
}

/// THE SIDE OF THE SESSION `there`, WHOSE DRIVER IS BEGUN (`driver`), on
/// the network a transfer is for. `holder`: set to the holder of that
/// side's token BEFORE THE SIDE MAKES A REQUEST, for a session beside the
/// home's own: it says how the sign-ins made for the side stand, whenever
/// it is asked ([`last_sign_in`]). THAT IS WHAT A CARRY'S RECORD IS
/// COUNTED BY ([`finish`]), AND NOTHING HERE IS SAID BY IT. (None is
/// handed out for the home's own session, since no such record is kept
/// for it: not where a living session of the home opens the side, and
/// not in a run of its own, as a send from a session beside the home's
/// to the home's network.)
///
/// WHERE THE SIDE COULD NOT BE OPENED, what is said, and that it waits
/// there (`link`: what it arrives by). THE SENTENCE GOES BY HOW THE OPEN
/// ENDED, whichever session the side is of, the home's own too:
///   - THE OPEN ENDED IN THE SIGN-IN ([`EndedInTheSignIn`], which says
///     every way): that this terminal has not been able to sign in there
///     ([`NOT_SIGNED_IN_THERE`]). The node refused the bridge's plugin
///     for what the session asked with, and the sign-in it came to could
///     not be made, or was refused, or gave a token the node refused too;
///     or none was begun for it, as where the key is locked or the
///     session's file says no token.
///   - OTHERWISE, that the network could not be reached
///     ([`NOT_REACHED_THERE`]): the open failed before any sign-in (its
///     node did not answer, the plugin is not there), or after one that
///     was made.
pub(crate) fn begun_there(
    there: &Place,
    driver: Driver,
    network: &str,
    link: &str,
    holder: &mut Option<crate::node::Held>,
) -> std::result::Result<Side, Finished> {
    if !there.home {
        *holder = Some(driver.apps.node.token.clone());
    }
    Side::with_the_bridge(there, driver).map_err(|error| {
        let said = match error.is::<EndedInTheSignIn>() {
            true => NOT_SIGNED_IN_THERE,
            false => NOT_REACHED_THERE,
        };
        let text = said.replace("{network}", network);
        waits(text, network, link, vec![format!("{error:#}")])
    })
}

/// [`finish`], with the handle on the holder of the side there
/// (`holder`: [`begun_there`]).
async fn finishing(
    setup: &Setup,
    here: &mut Side,
    network: &str,
    seq: u64,
    body: &str,
    unlock: &dyn Fn(&str) -> Unlock,
    asked: &mut dyn FnMut(Vec<String>) -> bool,
    said: &mut dyn FnMut(&str),
    holder: &mut Option<crate::node::Held>,
) -> Finished {
    let this = match here.call("this_chain", json!({})).await {
        Ok(Value::String(this)) => this,
        other => return not_asked(format!("this_chain: {other:?}")),
    };
    let link = link(network, &this, seq, body);
    // Nobody signed in there: nothing is tried there.
    let Some(there) = networks::on(&setup.home, network) else {
        return not_signed_in(&setup.home, network, &link);
    };
    let seen = match here.call("meet", json!({ "network": network })).await {
        Ok(seen) => seen,
        Err(refusal) => return refused_before(Before::Meet, network, &link, refusal),
    };
    let from = &here.place.address;
    let yes = SentTo::of(&setup.home);
    if !yes.has(from, network) {
        let lines = vec![
            format!("Finish what you send to {}", named(network, &seen)),
            format!("as your account {} there?", there.user()),
            "Each transfer you send there is then delivered by this terminal, with that account."
                .to_string(),
        ];
        if !asked(lines) {
            return waits(
                format!("Not finished on {network}: you did not say yes."),
                network,
                &link,
                Vec::new(),
            );
        }
        if let Err(error) = yes.add(from, network) {
            crate::dev_log(&format!(
                "the yes for {network} could not be written: {error:#}"
            ));
        }
    }
    let that = seen["chain"].as_str().unwrap_or_default().to_string();
    let key = there.session.key.clone().unwrap_or_default();
    if !unlock(&key).open(&setup.home, &key) {
        let mut finished = waits(
            format!("Your key for {network} is locked, so it waits there."),
            network,
            &link,
            Vec::new(),
        );
        finished.more.push(format!(
            "To unlock it: psicl login {} --network {network} --key {key}",
            there.user()
        ));
        return finished;
    }
    said(&format!("Delivering on {network}…"));
    let mut there = match open_there(setup, &there, network, &link, holder).await {
        Ok(side) => side,
        Err(finished) => return finished,
    };
    let changes = match there.call("follows", json!({ "from_chain": this })).await {
        Ok(changes) => changes,
        Err(refusal) => return refused_before(Before::Follows, network, &link, refusal),
    };
    let started = std::time::Instant::now();
    let proof = loop {
        match here
            .call(
                "export",
                json!({ "to_chain": that, "seq": seq, "changes": changes }),
            )
            .await
        {
            Ok(Value::String(proof)) => break proof,
            Ok(other) => {
                return waits(
                    "This network could not show that it was sent.".to_string(),
                    network,
                    &link,
                    vec![format!("export: {other}")],
                )
            }
            Err(refusal) if is_kind(&refusal, "not-ready") => {
                if started.elapsed() >= SHOWN_WITHIN {
                    return waits(
                        "After a minute this network still cannot show that it was sent."
                            .to_string(),
                        network,
                        &link,
                        vec![refusal],
                    );
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(refusal) => return refused_before(Before::Export, network, &link, refusal),
        }
    };
    let received = there
        .call(
            "receive_given",
            json!({ "from_chain": this, "seq": seq, "body": body, "proof": proof }),
        )
        .await;
    match received {
        Ok(received) => {
            let _ = here
                .call("arrived", json!({ "to_chain": that, "seq": seq }))
                .await;
            let details = vec![
                received["text"].as_str().unwrap_or_default().to_string(),
                format!("transfer {seq} from {this} to {that}"),
            ];
            Finished {
                arrived: true,
                nobody_signed_in: false,
                text: format!("Arrived on {network}."),
                more: Vec::new(),
                details,
                sign_in: LastSignIn::None,
            }
        }
        // (What is known there now says whether "not received" is so.)
        Err(refusal) => refused_there(&there.driver.known(), network, &link, refusal),
    }
}

// ---------------------------------------------------------------------
// `psicl send <amount> <token> [to] <name@network>`

pub struct SendArgs {
    pub amount: String,
    pub token: String,
    /// `to bob@closed.localhost`, or the address alone.
    pub to: Vec<String>,
    pub days: Option<u16>,
    pub from: Option<String>,
    pub yes: bool,
    pub details: bool,
}

/// Which session a send leaves from: `--from account@network` names any
/// signed-in session; without it, the home's own
/// ([`FROM_IS_REQUIRED_WITH_SEVERAL`] makes it be said where there are several).
pub fn source(
    places: &[Place],
    from: Option<&str>,
    home: &Home,
    required_with_several: bool,
) -> Result<Place> {
    let listed = || {
        places
            .iter()
            .map(|place| format!("  --from {}@{}", place.user(), place.address))
            .collect::<Vec<_>>()
            .join("\n")
    };
    match from {
        Some(from) => {
            let (account, network) = networks::name_at(from)
                .map_err(|error| anyhow!("--from is account@network: {error:#}"))?;
            match places.iter().find(|place| place.address == network) {
                Some(place) if place.user() == account => Ok(place.clone()),
                Some(place) => bail!(
                    "this terminal is signed in on {network} as {}, not as {account}.\nTo send as {account}: psicl login {account} --network {network}",
                    place.user()
                ),
                None => bail!("this terminal is not signed in on {network}.\n{}", networks::how_to_sign_in(home, &network)),
            }
        }
        None if required_with_several && places.len() > 1 => bail!(
            "this terminal is signed in on more than one network: say which you send from\n{}",
            listed()
        ),
        None => match places.iter().find(|place| place.home) {
            Some(place) => Ok(place.clone()),
            None if places.is_empty() => {
                bail!("nobody is signed in: `psicl login <account>` first")
            }
            None => bail!(
                "nobody is signed in on this terminal's own network: say which you send from\n{}",
                listed()
            ),
        },
    }
}

/// The receiver of a `psicl send`: `to name@network`, or `name@network`.
pub fn receiver(words: &[String]) -> Result<(String, String)> {
    match words {
        [to, at] if to == "to" => networks::name_at(at),
        [at] if at != "to" => networks::name_at(at),
        _ => bail!("who receives it? psicl send 10 psi to bob@closed.localhost"),
    }
}

/// The first line of every send: where from, where to, what. Before anything is signed.
pub fn from_to_line(from: &Place, name: &str, network: &str, amount: &str, token: &str) -> String {
    format!(
        "From {} on {} to {name} on {network}: {amount} {token}",
        from.user(),
        from.address
    )
}

fn ask(question: &str, yes: bool) -> bool {
    use std::io::Write;
    if yes {
        return true;
    }
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let read = std::io::stdin().read_line(&mut line).is_ok();
    // (An answer that was not typed at a terminal left no line end on the screen.)
    if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        println!();
    }
    read && matches!(line.trim(), "y" | "Y" | "yes")
}

/// HOW A `psicl send` ENDED ([`send`]).
pub struct Ended {
    /// `Ok(true)`: it arrived, or it waits there for a reason that was
    /// said plainly beforehand (nobody signed in there), with its link
    /// ([`Finished::ends_the_send`]). `Ok(false)`: it did not come to
    /// that, and why was said as it went. `Err`: it failed, in these
    /// words.
    pub came: Result<bool>,
    /// WHAT IS KNOWN OF THE TRANSACTIONS THAT WERE SENT WHILE IT RAN, on
    /// the network it leaves from: the record of the driver the send was
    /// made with ([`Driver::known`]). Nothing, where it ended before a
    /// driver was there.
    pub known: Known,
}

/// HOW A `psicl send` THAT FAILED ENDS ([`failed_end`]).
pub struct FailedEnd {
    /// "Nothing was sent" is so: no transaction that was sent while the
    /// send ran is known to be applied, and none has an outcome that is
    /// not known.
    pub nothing_was_sent: bool,
    /// The exit status of its run ([`crate::driver::status`]).
    pub status: i32,
}

/// HOW A `psicl send` THAT FAILED ENDS, by what is known of the
/// transactions that were sent while it ran (`known`): THE ONE PLACE THAT
/// SAYS SO, for the words of a refusal of the send ([`Refused`]) and for
/// the process (`main.rs`). The status is a failed command's
/// ([`Known::failed_status`]), and "Nothing was sent" is so exactly where
/// that status is the plain one: the two are of one value.
pub fn failed_end(known: &Known) -> FailedEnd {
    let status = known.failed_status();
    FailedEnd {
        nothing_was_sent: status == crate::driver::status::FAILED,
        status,
    }
}

/// THE SEND ITSELF WAS REFUSED (the bridge's `send_to`): what `psicl send`
/// fails with. ITS WORDS, by what is known when the refusal comes
/// ([`failed_end`]):
///   - NOTHING WAS SENT: "Nothing was sent: ", and the refusal's words as a
///     person reads them ([`words`]). The hold's words too, whole: a new
///     run is what a person does then.
///   - OTHERWISE (a refusal of that call can come after its transaction
///     was pushed: no word came of what became of it; it was applied and
///     what the plugin did next failed; the command ended at the hold
///     after it): the refusal's words alone. BUT NOT THE HOLD'S WORDS (a
///     refusal of the kind `not-live`): they say that a new run asks
///     again, and a new run of a send is a second transfer. In their place:
///     that no answer came, and no more ([`NOT_FINISHED_FROM_HERE`]). The
///     hold's words are for `--details`, and what is known of the
///     transactions is said by the run's own lines.
#[derive(Debug)]
pub struct Refused {
    nothing_was_sent: bool,
    refusal: String,
}

/// What a send says that ENDED AT THE HOLD WITH A TRANSACTION APPLIED OR
/// ONE WHOSE OUTCOME IS NOT KNOWN ([`Refused`]). IT NAMES NO PLACE WHERE
/// THE TRANSFER IS SHOWN, and no command: the call that would have given
/// the transfer's number and its link had no answer, so whether a list on
/// this device holds the transfer is not known here. What is known of the
/// transactions is said by the run's own lines.
const NOT_FINISHED_FROM_HERE: &str =
    "No answer came on this network, so the send was not finished from here.";

/// What a send says whose RECEIPT HAS NO NUMBER ([`said_of_the_receipt`]):
/// it was applied, and the read of the transfer's number gave none. A
/// send is finished with that number, so this one is not finished from
/// here. IT NAMES NO PLACE AND NO COMMAND: the bridge's plugin keeps no
/// row of a transfer it has no number for, so its list of what this
/// device sent does not show it.
const SENT_WITH_NO_NUMBER: &str = "Its number could not be read, so it was not finished from here, and it is not listed on this device.";

impl Refused {
    /// `known`: what is known when the refusal comes. `refusal`: as the
    /// plugin's call gave it, its kind in front.
    pub fn of(known: &Known, refusal: &str) -> Refused {
        Refused {
            nothing_was_sent: failed_end(known).nothing_was_sent,
            refusal: refusal.to_string(),
        }
    }

    /// Whether it is THE END AT THE HOLD (a refusal of the kind
    /// `not-live`).
    fn at_the_hold(&self) -> bool {
        is_kind(&self.refusal, psibase_client_plugin::kind::NOT_LIVE)
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.nothing_was_sent, self.at_the_hold()) {
            (true, _) => write!(f, "Nothing was sent: {}", words(&self.refusal)),
            (false, true) => write!(f, "{NOT_FINISHED_FROM_HERE}"),
            (false, false) => write!(f, "{}", words(&self.refusal)),
        }
    }
}

impl std::error::Error for Refused {}

/// WHAT A SEND SAYS OF THE RECEIPT THE BRIDGE ANSWERED IT WITH, line by
/// line, and the transfer's number where the receipt has one (the send is
/// finished with it, [`finish`]): that it was sent; with `--details`, the
/// transaction and its block; and, of a receipt with no number,
/// [`SENT_WITH_NO_NUMBER`]. ONE READ OF THE NUMBER decides both what is
/// said and whether the send goes on.
fn said_of_the_receipt(
    amount: &str,
    token: &str,
    to: &str,
    receipt: &Value,
    details: bool,
) -> (Vec<String>, Option<u64>) {
    let mut said = vec![format!("Sent {amount} {token} to {to}.")];
    if details {
        said.push(format!(
            "details: transaction {} in block {}",
            receipt["id"].as_str().unwrap_or_default(),
            receipt["block"]
        ));
    }
    let seq = receipt["seq"].as_u64();
    if seq.is_none() {
        said.push(SENT_WITH_NO_NUMBER.to_string());
    }
    (said, seq)
}

/// `psicl send`: sends on the source network, then finishes on the other.
/// What it came to, and with it what is known of the transactions that
/// were sent while it ran: ON EVERY END, since the driver the send is made
/// with is kept here and read when the send is over.
pub async fn send(setup: &Setup, args: SendArgs) -> Ended {
    let mut here = None;
    let came = sending(setup, args, &mut here).await;
    let known = here.map_or_else(Known::default, |side: Side| side.driver.known());
    Ended { came, known }
}

/// A send, with the side it leaves from kept in `leaves_from` from the
/// moment it is opened. THAT SIDE IS OPENED ONCE, whichever session it
/// is: one beside the home's own begins with the token its file says, as
/// the home's own does ([`Side::session`]).
async fn sending(setup: &Setup, args: SendArgs, leaves_from: &mut Option<Side>) -> Result<bool> {
    let (name, network) = receiver(&args.to)?;
    let from = source(
        &networks::signed_in(&setup.home),
        args.from.as_deref(),
        &setup.home,
        FROM_IS_REQUIRED_WITH_SEVERAL,
    )?;
    let token = args.token.trim().to_string();
    let amount = args.amount.trim().to_string();
    if network == from.address {
        bail!("{name}@{network} is on the network you send from: that is an ordinary transfer, and your wallet makes it. Open it with `psicl {WALLET}`.");
    }
    println!("{}", from_to_line(&from, &name, &network, &amount, &token));
    let here = leaves_from.insert(Side::open_saying(setup, &from, true, args.details).await?);
    // The person typed this network's address to psicl itself: asking it
    // which network it is needs no second question.
    let asks = format!("{RELAY}.{network}");
    let list = crate::outside::List::of(&setup.home, &here.driver.chain, &here.driver.user);
    let listed = list.has(BRIDGE, BRIDGE, &asks);
    list.set(BRIDGE, BRIDGE, &asks, true, crate::driver::now_ms())?;
    let seen = match here.call("meet", json!({ "network": network })).await {
        Ok(seen) => seen,
        Err(refusal) => {
            // Not a network this one can send to: nothing of it is kept.
            if !listed {
                let _ = list.set(BRIDGE, BRIDGE, &asks, false, crate::driver::now_ms());
            }
            if args.details {
                eprintln!("details: {refusal}");
            }
            bail!(
                "{network} could not be found from {}: {}",
                from.address,
                words(&refusal)
            );
        }
    };
    let there = networks::on(&setup.home, &network);
    let yes = SentTo::of(&setup.home);
    let first = !yes.has(&from.address, &network);
    if first {
        println!(
            "You have not sent to {network} from here before. To {}.",
            named(&network, &seen)
        );
    }
    match &there {
        Some(there) => println!("Your account {} on {network} completes the delivery.", there.user()),
        None => println!("You are not signed in on {network} in this terminal: it will wait there until somebody with an account there opens its link."),
    }
    if !ask("Send?", args.yes) {
        // (What was allowed in order to ask the network its name goes with the no.)
        if !listed {
            let _ = list.set(BRIDGE, BRIDGE, &asks, false, crate::driver::now_ms());
        }
        println!("Nothing was sent.");
        return Ok(false);
    }
    if first {
        yes.add(&from.address, &network)?;
    }
    // The key that signs the send: opened here, on the terminal, where it is locked.
    let key = from.session.key.clone().unwrap_or_default();
    if !Unlock::own(&setup.home, &key).open(&setup.home, &key) {
        bail!("the key `{key}` stayed locked. Nothing was sent.");
    }
    let to = format!("{name}@{network}");
    let request = json!({ "token": token, "amount": amount, "to": to, "days": args.days.unwrap_or(7), "from": { "trustee": "", "kind": 0, "tag": 0 } });
    let mut receipt = None;
    for _ in 0..4 {
        match here.call("send_to", request.clone()).await {
            Ok(sent) => {
                receipt = Some(sent);
                break;
            }
            // A network this device has not kept: the person saw it named, above.
            Err(refusal) if is_kind(&refusal, "not-met") => {
                let keep = json!({ "provider": seen["provider"].as_str().unwrap_or(&network), "chain": seen["chain"] });
                here.call("use_provider", keep)
                    .await
                    .map_err(|refusal| anyhow!("{}", words(&refusal)))?;
            }
            // The wallet asks: its own sentence, and the decision is made in the wallet's plugin, as its own view's.
            Err(refusal) if wallet_asks(&refusal).is_some() => {
                let (id, sentence) = wallet_asks(&refusal).unwrap();
                println!("Your wallet asks: {sentence}");
                let allow = ask("Approve?", args.yes);
                let wallet = reflect::Plugin::join(&mut here.driver, WALLET)?;
                let decided = wallet
                    .call(
                        &mut here.driver,
                        "decide",
                        &json!({ "id": id, "allow": allow }).to_string(),
                        &mut VecDeque::new(),
                    )
                    .await;
                if !allow {
                    println!("Declined. Nothing was sent.");
                    return Ok(false);
                }
                decided.map_err(|error| {
                    anyhow!(
                        "the wallet did not take the decision: {}",
                        words(&format!("{error:#}"))
                    )
                })?;
            }
            // Any other refusal of the send. THIS CALL IS THE ONE THAT
            // PUSHES A TRANSACTION, so what is known now says whether
            // nothing was sent ([`Refused`]).
            Err(refusal) => {
                if args.details {
                    eprintln!("details: {refusal}");
                }
                let known = here.driver.known();
                return Err(anyhow::Error::new(Refused::of(&known, &refusal)));
            }
        }
    }
    let Some(receipt) = receipt else {
        bail!("Nothing was sent: the wallet and the bridge did not come to agree. Try again.")
    };
    let (said, seq) = said_of_the_receipt(&amount, &token, &to, &receipt, args.details);
    for line in said {
        println!("{line}");
    }
    let Some(seq) = seq else {
        return Ok(false);
    };
    let path = receipt["link"].as_str().unwrap_or_default();
    let body = path
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("body="))
        .unwrap_or_default()
        .to_string();
    let home = setup.home.clone();
    let finished = finish(
        setup,
        here,
        &network,
        seq,
        &body,
        &|key| Unlock::own(&home, key),
        // (The yes was given above, for this network, before the send.)
        &mut |_| true,
        &mut |line| {
            if args.details {
                println!("details: {line}");
            }
        },
    )
    .await;
    println!("{}", finished.text);
    for line in &finished.more {
        println!("{line}");
    }
    if args.details {
        for line in finished.details.iter().filter(|line| !line.is_empty()) {
            println!("details: {line}");
        }
    }
    // (`there`: read before the send, where the person was told which of
    // the two it would be.)
    Ok(finished.ends_the_send(there.is_none()))
}

// ---------------------------------------------------------------------
// A view's `carry`: the same, asked by the bridge's view after its send.

/// Where a `carry`'s answer goes: a view that is a member of the broker,
/// or one this process runs outside it.
#[derive(Debug, Clone)]
pub enum Reply {
    Member(u64),
    Outside {
        seat: crate::views::SeatId,
        app: String,
        local: u64,
    },
}

/// What a carry's thread says to the driver's loop.
pub enum Event {
    /// psicl's own question for the person at `seat`; `answer` takes the yes or no.
    Ask {
        seat: crate::views::SeatId,
        lines: Vec<String>,
        answer: std::sync::mpsc::Sender<bool>,
    },
    /// The carry is over: what its view is answered; and, for the record
    /// of the carries to `network`, how the sign-ins stand that it made
    /// for the session there ([`Finished::sign_in`]; none where it did
    /// not come to finishing).
    Done {
        reply: Reply,
        carried: psibase_client_plugin::term::Carried,
        network: String,
        sign_in: LastSignIn,
    },
}

/// The questions of carries that are open, by their number.
#[derive(Default)]
pub struct Open {
    next: u64,
    answers: HashMap<u64, std::sync::mpsc::Sender<bool>>,
}

fn answer(
    driver: &mut Driver,
    reply: Reply,
    result: std::result::Result<psibase_client_plugin::term::Carried, String>,
) {
    let result = result.map(|carried| psio::to_pssz(&carried));
    match reply {
        Reply::Member(id) => match result {
            Ok(bytes) => driver
                .broker
                .host_reply(id, psibase_client_plugin::envelope::OK, bytes),
            Err(why) => driver.broker.host_fail(id, &why),
        },
        Reply::Outside { seat, app, local } => driver.answer_view(seat, &app, local, result),
    }
}

/// THE HOME'S OWN NETWORK AS A CARRY'S SIDE: the session `driver` runs
/// (its node, account and key), and what the drivers of the carry are made
/// with. The side there is reached WITH THIS SESSION'S OWN HOLDER
/// ([`Setup::own`]), which is read when something is sent: the token the
/// place's record names is only what the session held when the carry was
/// asked for, and nothing sends that.
pub(crate) fn home_side(driver: &Driver) -> (Place, Setup) {
    let node = driver.apps.node.clone();
    let session = Session {
        api: Some(node.api.clone()),
        proxy: node.proxy.clone(),
        ca: node.ca.clone(),
        chain: Some(driver.chain.clone()),
        user: Some(driver.user.clone()),
        token: node.token.get(),
        key: driver.key.clone(),
        // (Which sign-in of the home's it is plays no part in a transfer.)
        sign_in: None,
    };
    let here = Place {
        address: networks::address_of(&node.api),
        session,
        home: true,
    };
    let setup = Setup {
        home: driver.apps.home.clone(),
        dev: driver.apps.dev.clone(),
        local: node.local,
        own: Some(node.token),
    };
    (here, setup)
}

/// The bridge's view on `seat` asks to have a transfer finished on the
/// network it was sent to. Answered later ([`event`]).
pub fn asked(
    driver: &mut Driver,
    seat: crate::views::SeatId,
    app: &str,
    reply: Reply,
    body: &[u8],
) {
    if app != BRIDGE {
        return answer(
            driver,
            reply,
            Err(
                "only the bridge's view asks for a transfer to be finished on another network"
                    .to_string(),
            ),
        );
    }
    let Ok((network, seq, body)) = psio::from_pssz::<(String, u64, String)>(body) else {
        return answer(driver, reply, Err("carry: bad arguments".to_string()));
    };
    if networks::fault(&network).is_some() || driver.user.is_empty() {
        return answer(
            driver,
            reply,
            Err(format!("`{network}` is not a network's address")),
        );
    }
    // Nobody signed in there: said at once; nothing is started, and nothing is tried there.
    if networks::on(&driver.apps.home, &network).is_none() {
        let finished = not_signed_in(&driver.apps.home, &network, "");
        return answer(
            driver,
            reply,
            Ok(psibase_client_plugin::term::Carried {
                arrived: false,
                text: finished.text,
            }),
        );
    }
    // A sign-in this terminal made there for a carry came to nothing, and
    // no moment of the bridge's view has come since that was past the
    // wait: said at once; nothing is opened, and neither network is asked
    // anything.
    if driver.carry_waits(&network) {
        return answer(
            driver,
            reply,
            Ok(psibase_client_plugin::term::Carried {
                arrived: false,
                text: NOT_SIGNED_IN_THERE.replace("{network}", &network),
            }),
        );
    }
    let (here, setup) = home_side(driver);
    // What THIS terminal gave or lends for the key there, as for a transaction of its own.
    let key_there = networks::on(&setup.home, &network)
        .and_then(|there| there.session.key)
        .unwrap_or_default();
    let terminal = driver.terminal(seat);
    let given = terminal.passphrase.clone();
    let kept = if given.is_none() {
        terminal.kept.of(&key_there)
    } else {
        Vec::new()
    };
    let tx = driver.tx.clone();
    std::thread::spawn(move || {
        let send = |event| {
            let _ = tx.send(crate::driver::Msg::Across(event));
        };
        let failed = |text: String| psibase_client_plugin::term::Carried {
            arrived: false,
            text,
        };
        // (With what is answered: how the sign-ins made there stand.)
        let (carried, sign_in) = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Err(error) => (
                failed(format!(
                    "It was sent; this terminal could not finish it: {error}"
                )),
                LastSignIn::None,
            ),
            Ok(runtime) => runtime.block_on(async {
                let mut side = match Side::open(&setup, &here, false).await {
                    Ok(side) => side,
                    Err(error) => {
                        return (
                            failed(format!(
                                "It was sent; this terminal could not finish it: {error:#}"
                            )),
                            LastSignIn::None,
                        )
                    }
                };
                let unlock = |key: &str| Unlock {
                    given: given.clone(),
                    kept: if key == key_there {
                        kept.clone()
                    } else {
                        Vec::new()
                    },
                    prompt: false,
                };
                let mut asked = |lines: Vec<String>| {
                    let (answer, answered) = std::sync::mpsc::channel();
                    send(Event::Ask {
                        seat,
                        lines,
                        answer,
                    });
                    answered.recv().unwrap_or(false)
                };
                let finished = finish(
                    &setup,
                    &mut side,
                    &network,
                    seq,
                    &body,
                    &unlock,
                    &mut asked,
                    &mut |_| {},
                )
                .await;
                for line in &finished.details {
                    crate::dev_log(&format!("carry to {network}: {line}"));
                }
                // (A view shows one line; the link is in its own list.)
                let text = match finished
                    .more
                    .iter()
                    .find(|line| line.starts_with("To unlock it"))
                {
                    Some(how) => format!("{} {how}", finished.text),
                    None => finished.text,
                };
                let carried = psibase_client_plugin::term::Carried {
                    arrived: finished.arrived,
                    text,
                };
                (carried, finished.sign_in)
            }),
        };
        send(Event::Done {
            reply,
            carried,
            network,
            sign_in,
        });
    });
}

/// A carry's thread said something: the driver's loop acts on it. A CARRY
/// THAT IS OVER IS COUNTED HERE, in the living session's driver, ONCE,
/// where the sign-ins it made on the other network came to nothing, and
/// the record of that network's carries ends where its sign-in was made
/// ([`Driver::carry_ended`]); then its view is answered.
pub fn event(driver: &mut Driver, event: Event) {
    match event {
        Event::Done {
            reply,
            carried,
            network,
            sign_in,
        } => {
            driver.carry_ended(&network, sign_in);
            answer(driver, reply, Ok(carried))
        }
        Event::Ask {
            seat,
            lines,
            answer,
        } => {
            // A terminal that left, or one nobody sits at: nobody said yes.
            if !driver.seats().contains(&seat) || driver.term(seat).unattended.is_some() {
                let _ = answer.send(
                    driver
                        .term(seat)
                        .unattended
                        .as_ref()
                        .is_some_and(|unattended| unattended.approve)
                        && driver.seats().contains(&seat),
                );
                return;
            }
            driver.across.next += 1;
            let id = driver.across.next;
            driver.across.answers.insert(id, answer);
            let mut lines = lines;
            let title = lines.remove(0);
            driver.ask(
                Some(seat),
                crate::driver::Question {
                    app: BRIDGE.to_string(),
                    title,
                    lines,
                    kind: crate::driver::QuestionKind::Across { id },
                },
            );
        }
    }
}

/// The person answered psicl's question `id` (anything but yes is no).
pub fn answered(driver: &mut Driver, id: u64, yes: bool) {
    if let Some(answer) = driver.across.answers.remove(&id) {
        let _ = answer.send(yes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::tests::a_driver;
    use crate::driver::Whose;
    use crate::views::tests::Fake;
    use psibase_client_plugin::envelope::{Envelope, ERROR, HOST};

    /// `app`'s view on terminal 1 asks the client to carry (its request `number`).
    fn carries(driver: &mut Driver, view: &Fake, app: &str, number: u64, network: &str) {
        view.will_say(Envelope {
            instance: view.instance(),
            request: number,
            to: HOST.to_string(),
            method: "carry".to_string(),
            body: psio::to_pssz(&(network.to_string(), 7u64, "Qk9EWQ".to_string())),
            ..Envelope::default()
        });
        driver.tell_view(1, app, "poke", vec![]);
        driver.settle();
    }

    #[test]
    fn a_carry_is_the_bridges_view_alone_and_nothing_is_tried_where_nobody_is_signed_in() {
        let (mut driver, _plugin, _home) = a_driver("carry", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let (shop, bridge) = (Fake::default(), Fake::default());
        driver.open_view(1, "shop", Box::new(shop.clone()));
        driver.open_view(1, BRIDGE, Box::new(bridge.clone()));
        driver.settle();
        // Another app's view: refused. No view gains a call on another network.
        carries(&mut driver, &shop, "shop", 5, "closed.localhost:8843");
        let replies = shop.replies(5);
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].0, ERROR);
        assert!(psio::from_pssz::<String>(&replies[0].1)
            .unwrap()
            .contains("only the bridge's view"));
        // What is no network's address: refused.
        carries(&mut driver, &bridge, BRIDGE, 6, "closed.localhost/../x");
        assert_eq!(bridge.replies(6)[0].0, ERROR);
        // The bridge's view, a network nobody is signed in on in this home: answered at once, in words, as the view reads it.
        carries(&mut driver, &bridge, BRIDGE, 7, "closed.localhost:8843");
        let replies = bridge.replies(7);
        assert_eq!(replies.len(), 1);
        assert_ne!(replies[0].0, ERROR);
        let (arrived, text) = psio::from_pssz::<(bool, String)>(&replies[0].1).unwrap();
        assert_eq!((arrived, text.as_str()), (false, "You are not signed in on closed.localhost:8843 in this terminal, so it waits there."));
        assert!(driver.question(1).is_none(), "nobody is asked anything");
    }

    fn place(address: &str, user: &str, home: bool) -> Place {
        Place {
            address: address.to_string(),
            session: Session {
                api: Some(networks::api_of(address)),
                user: Some(user.to_string()),
                ..Session::default()
            },
            home,
        }
    }

    fn home() -> Home {
        Home(std::env::temp_dir().join(format!("psicl-across-test-{}", std::process::id())))
    }

    #[test]
    fn a_refusal_is_read_by_its_kind_and_shown_without_it() {
        assert!(is_kind(
            "not-ready: this chain cannot show it yet",
            "not-ready"
        ));
        assert!(is_kind(
            "plugin: bridge: not-met: closed.localhost was not sent to before",
            "not-met"
        ));
        assert!(!is_kind("chain: it is not-ready", "not-ready"));
        assert_eq!(
            words("chain: not-ready: This network cannot show it yet"),
            "This network cannot show it yet"
        );
        assert_eq!(
            words("The balance is too low: 3 psi"),
            "The balance is too low: 3 psi"
        );
        assert_eq!(
            words("declined: you did not approve"),
            "you did not approve"
        );
    }

    #[test]
    fn the_wallets_question_is_its_id_and_its_sentence() {
        let refusal = "needs-user: tokens 9f3a01: bridge asks to move 10 psi out of your balance";
        assert_eq!(
            wallet_asks(refusal),
            Some((
                "9f3a01".to_string(),
                "bridge asks to move 10 psi out of your balance".to_string()
            ))
        );
        assert_eq!(wallet_asks("needs-user: no-terminal: nobody is here"), None);
        assert_eq!(wallet_asks("declined: no"), None);
    }

    #[test]
    fn the_receiver_is_written_with_or_without_to() {
        let words = |text: &str| {
            text.split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        let bob = ("bob".to_string(), "closed.localhost:8843".to_string());
        assert_eq!(
            receiver(&words("to bob@closed.localhost:8843")).unwrap(),
            bob
        );
        assert_eq!(receiver(&words("bob@closed.localhost:8843")).unwrap(), bob);
        assert!(
            receiver(&words("to")).is_err()
                && receiver(&words("")).is_err()
                && receiver(&words("to bob")).is_err()
        );
        assert!(receiver(&words("bob@closed.localhost extra")).is_err());
    }

    #[test]
    fn the_source_is_the_homes_session_unless_from_names_another() {
        let home = home();
        let places = [
            place("open.localhost:8841", "alice", true),
            place("closed.localhost:8843", "alicia", false),
        ];
        assert_eq!(
            source(&places, None, &home, false).unwrap().address,
            "open.localhost:8841"
        );
        let other = source(&places, Some("alicia@closed.localhost:8843"), &home, false).unwrap();
        assert_eq!(
            (other.address.as_str(), other.user()),
            ("closed.localhost:8843", "alicia")
        );
        assert_eq!(
            source(&places, Some("alice@open.localhost:8841"), &home, true)
                .unwrap()
                .user(),
            "alice"
        );
        // Not that account there; not signed in there: refused, with what to run.
        let error = |from: Option<&str>, places: &[Place], required| {
            format!("{:#}", source(places, from, &home, required).err().unwrap())
        };
        let wrong = error(Some("bob@closed.localhost:8843"), &places, false);
        assert!(
            wrong.contains("signed in on closed.localhost:8843 as alicia, not as bob")
                && wrong.contains("psicl login bob --network closed.localhost:8843"),
            "{wrong}"
        );
        let nowhere = error(Some("alice@third.example"), &places, false);
        assert!(
            nowhere.starts_with("this terminal is not signed in on third.example.")
                && nowhere.contains("psicl login <account> --network third.example"),
            "{nowhere}"
        );
        assert!(error(Some("alice"), &places, false).starts_with("--from is account@network"));
        // The rule that can be switched on: with several, the source is said.
        let several = error(None, &places, true);
        assert!(
            several.contains("say which you send from")
                && several.contains("--from alice@open.localhost:8841")
                && several.contains("--from alicia@closed.localhost:8843"),
            "{several}"
        );
        assert_eq!(
            source(&places[..1], None, &home, true).unwrap().user(),
            "alice"
        );
        // Nobody on the home's own network: never a guess.
        assert!(error(None, &places[1..], false).contains("--from alicia@closed.localhost:8843"));
        assert!(error(None, &[], false).contains("nobody is signed in"));
    }

    #[test]
    fn what_a_person_reads() {
        let from = place("open.localhost:8841", "alice", true);
        assert_eq!(
            from_to_line(&from, "bob", "closed.localhost:8843", "10", "psi"),
            "From alice on open.localhost:8841 to bob on closed.localhost:8843: 10 psi"
        );
        assert_eq!(
            named(
                "closed.localhost:8843",
                &json!({ "name": "closed-network", "same_name": false })
            ),
            "closed.localhost:8843, which calls itself \"closed-network\""
        );
        assert_eq!(
            named("closed.localhost:8843", &json!({ "name": "" })),
            "closed.localhost:8843 (its name is not confirmed here yet)"
        );
        assert!(named(
            "x.example",
            &json!({ "name": "open-network", "same_name": true })
        )
        .contains("another network known here uses the same name"));
        assert_eq!(
            link("closed.localhost:8843", "ab12", 7, "Qk9EWQ"),
            "https://home.closed.localhost:8843/@bridge/receive?from=ab12&n=7&body=Qk9EWQ"
        );
        // Nobody signed in there: said plainly, with the link and the two commands; no word of how it is shown.
        let waits = not_signed_in(
            &home(),
            "closed.localhost:8843",
            "https://home.closed.localhost:8843/@bridge/receive?from=ab12&n=7&body=Qk9EWQ",
        );
        assert!(!waits.arrived);
        assert_eq!(
            waits.text,
            "You are not signed in on closed.localhost:8843 in this terminal, so it waits there."
        );
        assert_eq!(
            waits.more[0],
            "It arrives when somebody with an account on closed.localhost:8843 opens:"
        );
        assert_eq!(
            waits.more[1],
            "  https://home.closed.localhost:8843/@bridge/receive?from=ab12&n=7&body=Qk9EWQ"
        );
        assert!(waits
            .more
            .iter()
            .any(|line| line.contains("psicl login <account> --network closed.localhost:8843")));
        let all = format!("{} {}", waits.text, waits.more.join(" ")).to_lowercase();
        for jargon in ["proof", "provider", "channel", "outside host", "chain"] {
            assert!(!all.contains(jargon), "{jargon}: {all}");
        }
    }

    const THERE: &str = "closed.localhost:8843";
    const ITS_LINK: &str =
        "https://home.closed.localhost:8843/@bridge/receive?from=ab12&n=7&body=Qk9EWQ";
    /// The end at the hold of the delivery's call there, as that call gives it.
    const AT_THE_HOLD_THERE: &str = "not-live: updates of bridge are on hold since a subscription came to nothing, and this command has no answer. This run does not ask again; a new run asks again at once.";

    /// What is known on the network a transfer is for when the delivery's
    /// call there is refused: how many the delivery sent there (signed and
    /// pushed), and of how many the outcome is not known. None applied.
    fn known_there(sent: usize, not_known: usize) -> Known {
        Known {
            applied: Vec::new(),
            not_known,
            sent,
        }
    }

    /// And where one was applied there, in block 61: `whose`.
    fn applied_there(whose: Whose) -> Known {
        Known {
            applied: vec![(61, whose)],
            not_known: 0,
            sent: 1,
        }
    }

    /// A delivery that may have been received: its line, the link for
    /// where it was not, and the refusal for `--details`.
    fn not_known_whether(refusal: &str) -> Finished {
        Finished {
            arrived: false,
            nobody_signed_in: false,
            text: "It is not known whether it was received on closed.localhost:8843: look there."
                .to_string(),
            more: vec![
                "If it was not received, it arrives when somebody with an account on closed.localhost:8843 opens:".to_string(),
                format!("  {ITS_LINK}"),
            ],
            details: vec![refusal.to_string()],
            sign_in: LastSignIn::None,
        }
    }

    /// One that waits there: `text`, the link it arrives by, and the
    /// refusal for `--details`.
    fn waits_there(text: &str, refusal: &str) -> Finished {
        Finished {
            arrived: false,
            nobody_signed_in: false,
            text: text.to_string(),
            more: vec![
                "It arrives when somebody with an account on closed.localhost:8843 opens:"
                    .to_string(),
                format!("  {ITS_LINK}"),
            ],
            details: vec![refusal.to_string()],
            sign_in: LastSignIn::None,
        }
    }

    #[test]
    fn a_delivery_refused_with_nothing_applied_or_open_there_was_not_received() {
        // Nothing was pushed there; and one was, which the network refused.
        for known in [known_there(0, 0), known_there(1, 0)] {
            let refusal = "chain: the transfer names another receiver";
            assert_eq!(
                refused_there(&known, THERE, ITS_LINK, refusal.to_string()),
                waits_there(
                    "It was not received on closed.localhost:8843: the transfer names another receiver",
                    refusal
                ),
                "{known:?}"
            );
        }
    }

    #[test]
    fn a_delivery_whose_outcome_is_not_known_there_is_not_said_to_be_not_received() {
        let refusal = "unknown-outcome: the connection ended";
        assert_eq!(
            refused_there(&known_there(1, 1), THERE, ITS_LINK, refusal.to_string()),
            not_known_whether(refusal)
        );
    }

    #[test]
    fn a_delivery_refused_after_one_was_applied_there_is_not_said_to_be_not_received() {
        // The delivery's own; and one a plugin there sent of its own accord.
        for whose in [Whose::TheCommands, Whose::OwnAccord(BRIDGE.to_string())] {
            let refusal = "chain: the token's name could not be read";
            assert_eq!(
                refused_there(
                    &applied_there(whose.clone()),
                    THERE,
                    ITS_LINK,
                    refusal.to_string()
                ),
                not_known_whether(refusal),
                "{whose:?}"
            );
        }
    }

    #[test]
    fn a_delivery_ended_at_the_hold_with_nothing_applied_or_open_there_got_no_answer() {
        // Nothing was pushed there; and one was, which the network refused.
        for known in [known_there(0, 0), known_there(1, 0)] {
            assert_eq!(
                refused_there(&known, THERE, ITS_LINK, AT_THE_HOLD_THERE.to_string()),
                waits_there(
                    "No answer came on closed.localhost:8843, so it waits there.",
                    AT_THE_HOLD_THERE
                ),
                "{known:?}"
            );
        }
    }

    #[test]
    fn a_delivery_ended_at_the_hold_with_one_applied_or_open_there_says_not_known_once() {
        // The hold's words say what is known there themselves: they are not in the line.
        let ended = [
            (known_there(1, 1), " The outcome of a transaction sent while this command ran is not known: look before sending it again."),
            (applied_there(Whose::TheCommands), " The transaction this command sent was applied."),
        ];
        for (known, said) in ended {
            let refusal = format!("{AT_THE_HOLD_THERE}{said}");
            assert_eq!(
                refused_there(&known, THERE, ITS_LINK, refusal.clone()),
                not_known_whether(&refusal),
                "{known:?}"
            );
        }
    }

    #[test]
    fn the_kind_in_a_refusals_words_does_not_decide_where_nothing_is_open_there() {
        let refusal = "unknown-outcome: the connection ended";
        assert_eq!(
            refused_there(&known_there(0, 0), THERE, ITS_LINK, refusal.to_string()),
            waits_there(
                "It was not received on closed.localhost:8843: the connection ended",
                refusal
            )
        );
    }

    #[test]
    fn a_send_that_waits_where_nobody_is_signed_in_ends_as_the_person_was_told() {
        assert!(not_signed_in(&home(), THERE, ITS_LINK).ends_the_send(true));
    }

    #[test]
    fn a_send_whose_link_could_not_be_made_did_not_come_to_its_end() {
        // Nobody is signed in there, the person was told it would wait for its link, and no link is printed.
        assert!(
            !not_asked("this_chain: Err(\"the node could not be reached\")".to_string())
                .ends_the_send(true)
        );
    }

    #[test]
    fn a_send_told_of_a_delivery_that_finds_nobody_signed_in_did_not_come_to_its_end() {
        // An account was signed in there before the send, and none is when the delivery begins.
        assert!(!not_signed_in(&home(), THERE, ITS_LINK).ends_the_send(false));
    }

    #[test]
    fn a_send_whose_delivery_was_tried_and_refused_did_not_come_to_its_end() {
        // Whatever was said before the send: an account is signed in there by now.
        for told_it_waits in [false, true] {
            let refusal = "chain: the transfer names another receiver";
            assert!(
                !refused_there(&known_there(0, 0), THERE, ITS_LINK, refusal.to_string())
                    .ends_the_send(told_it_waits),
                "{told_it_waits}"
            );
        }
    }

    #[test]
    fn a_send_that_arrived_came_to_its_end() {
        let arrived = Finished {
            arrived: true,
            nobody_signed_in: false,
            text: "Arrived on closed.localhost:8843.".to_string(),
            more: Vec::new(),
            details: Vec::new(),
            sign_in: LastSignIn::None,
        };
        for told_it_waits in [false, true] {
            assert!(arrived.ends_the_send(told_it_waits), "{told_it_waits}");
        }
    }

    /// WHAT A SEND SAYS OF ITS RECEIPT ([`said_of_the_receipt`], whose
    /// lines `sending` prints as they are). OF A RECEIPT WITH NO NUMBER:
    /// that it was sent, then that its number could not be read, so it was
    /// not finished from here and is not listed on this device, whole. No
    /// place and no command is named, and no number is given, so the send
    /// ends there. With `--details` the transaction and its block stand
    /// between the two lines. A RECEIPT WITH A NUMBER says that it was
    /// sent and no more, and gives the number.
    /// THE FAULTS: the sentence in the words it had before these, which
    /// name a list; every receipt taken as one with no number; the line
    /// of the transaction left out under `--details`.
    #[test]
    fn a_send_whose_receipt_has_no_number_says_that_it_is_not_listed_on_this_device() {
        let to = format!("bob@{THERE}");
        let said =
            |receipt: &Value, details| said_of_the_receipt("10", "gold", &to, receipt, details);
        let no_number = json!({ "id": "5e1f", "block": 61, "seq": null });
        let numbered = json!({ "id": "5e1f", "block": 61, "seq": 20 });
        let sent = "Sent 10 gold to bob@closed.localhost:8843.".to_string();
        let not_listed = "Its number could not be read, so it was not finished from here, and it is not listed on this device.".to_string();
        assert_eq!(
            [
                said(&no_number, false),
                said(&no_number, true),
                said(&numbered, false),
            ],
            [
                (vec![sent.clone(), not_listed.clone()], None),
                (
                    vec![
                        sent.clone(),
                        "details: transaction 5e1f in block 61".to_string(),
                        not_listed
                    ],
                    None
                ),
                (vec![sent], Some(20)),
            ]
        );
    }

    #[test]
    fn a_call_on_the_network_sent_from_that_ended_at_the_hold_says_that_no_answer_came_on_it() {
        // `meet` and `export`: the hold's words alone, and with what they say of a transaction.
        for call in [Before::Meet, Before::Export] {
            for said in ["", " The transaction this command sent was applied."] {
                let refusal = format!("{AT_THE_HOLD_THERE}{said}");
                assert_eq!(
                    refused_before(call, THERE, ITS_LINK, refusal.clone()),
                    waits_there(
                        "No answer came on this network, so it waits on closed.localhost:8843.",
                        &refusal
                    ),
                    "{call:?} {said:?}"
                );
            }
        }
    }

    #[test]
    fn a_call_on_the_network_it_is_for_that_ended_at_the_hold_says_that_no_answer_came_there() {
        // `follows`: the first call that is made there.
        assert_eq!(
            refused_before(
                Before::Follows,
                THERE,
                ITS_LINK,
                AT_THE_HOLD_THERE.to_string()
            ),
            waits_there(
                "No answer came on closed.localhost:8843, so it waits there.",
                AT_THE_HOLD_THERE
            )
        );
    }

    #[test]
    fn a_call_before_the_delivery_that_was_refused_otherwise_says_what_could_not_be_done_and_why() {
        let refusal = "chain: no such network is listed";
        let said = [
            (
                Before::Meet,
                "closed.localhost:8843 could not be found from here: no such network is listed",
            ),
            (
                Before::Follows,
                "closed.localhost:8843 cannot hear from this network: no such network is listed",
            ),
            (
                Before::Export,
                "This network could not show that it was sent: no such network is listed",
            ),
        ];
        for (call, text) in said {
            assert_eq!(
                refused_before(call, THERE, ITS_LINK, refusal.to_string()),
                waits_there(text, refusal),
                "{call:?}"
            );
        }
    }

    /// THE SESSION THERE COULD NOT BE BEGUN ([`open_there`]'s own arm). The
    /// place names no node, so the open ends where its node would be named
    /// ([`Side::args`]): before a driver is made, and before anybody is
    /// asked anything. What is said is that the network could not be
    /// reached, with the link it arrives by, and the open's own words are
    /// kept for `--details`.
    #[tokio::test]
    async fn a_session_that_could_not_be_begun_there_is_a_network_that_could_not_be_reached() {
        let setup = Setup {
            home: home(),
            dev: HashMap::new(),
            local: false,
            own: None,
        };
        let mut there = place(THERE, "alicia", false);
        there.session.api = None;
        let mut holder = None;
        let ended = open_there(&setup, &there, THERE, ITS_LINK, &mut holder).await;
        assert_eq!(
            ended.err(),
            Some(waits_there(
                "closed.localhost:8843 could not be reached, so it waits there.",
                "no node"
            ))
        );
    }
}
