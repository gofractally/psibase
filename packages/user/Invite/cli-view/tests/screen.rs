//! The invite app's view without a client or a node: its screen is
//! delivered a size and keys by hand, a fake plugin answers what the view
//! asks, and the frames it sends are read back as text.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use invite_cli_view::__dispatcher as view;
use invite_cli_view::{DECIDE_IN_WALLET, LINK_NOTE};
use invite_client_api::{self as api, api::args};
use p256::pkcs8::{DecodePrivateKey, EncodePublicKey};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Identity, Key};
use sha2::{Digest, Sha256};

const PLUGIN: &str = "invite";
const NETWORK: &str = "net.example";

const READY: &str = "Invite ready.";
const CANCELLED: &str = "Invite cancelled. Its fuel and gift are back in your invite deposit: the next invite uses them first, and your wallet lists them under what is held for you.";
const RECLAIMED: &str = "The fuel and the gift are back in your invite deposit: the next invite uses them first, and your wallet lists them under what is held for you.";
/// What the wallet answers where the person has to decide first.
const WALLET_ASKS: &str =
    "needs-user: tokens 0123456789abcdef0123456789abcdef: approve this payment in your wallet";

/// The fake plugin: what it holds, what it was asked, what it refuses.
#[derive(Default)]
struct World {
    quote: api::Quote,
    invites: Vec<api::Invite>,
    refuse: Option<(&'static str, &'static str)>,
    asked: Vec<Envelope>,
    frame: Option<Frame>,
}

fn ok<T: psio::pssz::PsszPack<psio::Pssz>>(value: &T) -> Result<Vec<u8>, String> {
    Ok(psio::to_pssz(value))
}

/// `(n).toString(36)`, worked out here on its own.
fn base36(mut n: u32) -> String {
    let mut out = String::new();
    while n > 0 {
        out.insert(
            0,
            b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize] as char,
        );
        n /= 36;
    }
    out
}

/// The link `ui/src/link.ts` builds: `${origin}/i/${id.toString(36)}#${secret}`.
fn page_link(id: u32, secret: &str) -> String {
    format!("https://invite.{NETWORK}/i/{}#{secret}", base36(id))
}

fn unb64(text: &str) -> Vec<u8> {
    let value = |c: u8| {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
            .iter()
            .position(|l| *l == c)
            .expect("base64url") as u32
    };
    let mut out = Vec::new();
    for chunk in text.as_bytes().chunks(4) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, c)| n | value(*c) << (18 - 6 * i));
        out.extend(&n.to_be_bytes()[1..chunk.len()]);
    }
    out
}

impl World {
    fn answer(&mut self, e: &Envelope) -> Result<Vec<u8>, String> {
        if let Some((method, words)) = self.refuse {
            if e.method == method {
                return Err(words.to_string());
            }
        }
        let b = &e.body[..];
        match e.method.as_str() {
            "quote" => ok(&self.quote),
            "invites" => ok(&self.invites),
            "create" => {
                let a = psio::from_pssz::<args::create>(b).unwrap();
                // As the plugin: the invite is open, and this device keeps its link's secret.
                self.invites.insert(
                    0,
                    api::Invite {
                        id: a.id,
                        address: base36(a.id),
                        fuel: a.fuel,
                        gift: a.gift,
                        label: "psi".into(),
                        state: "open".into(),
                        expires: 1_797_516_300,
                        secret: a.secret,
                        ..api::Invite::default()
                    },
                );
                ok(&api::Done {
                    text: READY.into(),
                    block: 7,
                })
            }
            "cancel" => {
                let id = psio::from_pssz::<args::cancel>(b).unwrap().id;
                let invite = self
                    .invites
                    .iter_mut()
                    .find(|i| i.id == id)
                    .expect("an invite");
                (invite.state, invite.secret) = ("cancelled".into(), String::new());
                ok(&api::Done {
                    text: CANCELLED.into(),
                    block: 8,
                })
            }
            "reclaim" => {
                let id = psio::from_pssz::<args::reclaim>(b).unwrap().id;
                self.invites
                    .iter_mut()
                    .find(|i| i.id == id)
                    .expect("an invite")
                    .reclaimable = false;
                ok(&api::Done {
                    text: RECLAIMED.into(),
                    block: 9,
                })
            }
            other => panic!("the view asked its plugin for {other}"),
        }
    }

    /// Answers what the view asks until it asks nothing more.
    fn pump(&mut self) {
        loop {
            let sent = client::sent();
            if sent.is_empty() {
                return;
            }
            for e in sent {
                // A view sends to its own app's plugin and to the screen, nothing else.
                assert!(e.to == HOST || e.to == PLUGIN, "{e:?}");
                if e.to == HOST {
                    match e.method.as_str() {
                        "frame" => {
                            self.frame = Some(psio::from_pssz::<(Frame,)>(&e.body).unwrap().0)
                        }
                        // What the network is called is the client's to say.
                        "identity" => client::reply(
                            view,
                            e.request,
                            OK,
                            psio::to_pssz(&Identity {
                                user: "alice".into(),
                                network: NETWORK.into(),
                                accounts: vec![],
                            }),
                        ),
                        "hint" | "quit" => self.asked.push(e),
                        other => panic!("the view asked its client for {other}"),
                    }
                    continue;
                }
                match self.answer(&e) {
                    Ok(body) => client::reply(view, e.request, OK, body),
                    Err(words) => {
                        client::reply(view, e.request, ERROR, psio::to_pssz(&words.to_string()))
                    }
                }
                self.asked.push(e);
            }
        }
    }

    fn open(mut self) -> World {
        client::reset();
        client::login(view, "alice", PLUGIN, "c0ffee");
        assert!(
            client::sent().is_empty(),
            "a view does nothing until it has a screen"
        );
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(110u16, 30u16)));
        self.pump();
        assert_eq!(self.commands(), ["quote", "invites"]);
        self.asked.clear();
        self
    }

    fn key(&mut self, code: &str) {
        let key = Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.pump();
    }

    fn type_in(&mut self, text: &str) {
        for c in text.chars() {
            self.key(&c.to_string());
        }
    }

    /// What the plugin was asked, in order.
    fn commands(&self) -> Vec<&str> {
        self.asked
            .iter()
            .filter(|e| e.to == PLUGIN)
            .map(|e| e.method.as_str())
            .collect()
    }

    fn last(&self, method: &str) -> &Envelope {
        self.asked
            .iter()
            .rev()
            .find(|e| e.to == PLUGIN && e.method == method)
            .unwrap_or_else(|| panic!("{method} was not asked: {:?}", self.commands()))
    }

    fn screen(&self) -> String {
        let frame = self.frame.as_ref().expect("a frame");
        let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
        for run in &frame.runs {
            for (i, ch) in run.text.chars().enumerate() {
                if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                    *cell = ch;
                }
            }
        }
        rows.into_iter()
            .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The screen's text with its line breaks taken out: a long line is wrapped.
    fn flat(&self) -> String {
        self.screen()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The line of the screen that has `text`.
    fn line(&self, text: &str) -> String {
        let screen = self.screen();
        screen
            .lines()
            .find(|l| l.contains(text))
            .unwrap_or_else(|| panic!("{text:?} is not shown:\n{screen}"))
            .to_string()
    }
}

fn quote(deposit: &str, deposit_units: &str) -> api::Quote {
    api::Quote {
        available: true,
        label: "psi".into(),
        precision: 4,
        cost: "1.0224".into(),
        cost_units: "10224".into(),
        deposit: deposit.into(),
        deposit_units: deposit_units.into(),
    }
}

fn invite(id: u32, state: &str) -> api::Invite {
    api::Invite {
        id,
        address: base36(id),
        fuel: "10".into(),
        gift: "2.5".into(),
        label: "psi".into(),
        state: state.into(),
        expires: 1_797_516_300,
        ..api::Invite::default()
    }
}

/// Four invites as the plugin lists them, the newest first: an open one of
/// this device, one that was used, one that ran out and can be taken back,
/// and a cancelled one.
fn world() -> World {
    let mut used = invite(2000, "used");
    (used.account, used.favor) = ("bob".into(), "125000".into());
    (used.whom, used.in_contacts) = ("Mom".into(), true);
    let mut ran_out = invite(3000, "expired");
    ran_out.reclaimable = true;
    let mut open = invite(123456789, "open");
    open.secret = "c2VjcmV0LW9mLWEtbGluaw".into();
    World {
        quote: quote("0", "0"),
        invites: vec![open, used, ran_out, invite(4000, "cancelled")],
        ..World::default()
    }
}

#[test]
fn no_invite_is_said_as_none() {
    let w = World {
        quote: quote("0", "0"),
        ..World::default()
    }
    .open();
    let screen = w.flat();
    assert!(screen.contains("No invites yet. n makes one."), "{screen}");
    assert!(screen.contains("An invite takes its fuel, its gift and 1.0224 psi for the network. Your invite deposit holds 0 psi."), "{screen}");
}

#[test]
fn a_list_that_cannot_be_read_is_said_and_not_shown_as_none() {
    let w = World {
        refuse: Some(("invites", "the node did not answer")),
        ..World::default()
    }
    .open_refused();
    let screen = w.flat();
    assert!(
        screen.contains("the node did not answer") && !screen.contains("No invites yet"),
        "{screen}"
    );
}

impl World {
    /// As `open`, where the plugin refuses something of the first read.
    fn open_refused(mut self) -> World {
        client::reset();
        client::login(view, "alice", PLUGIN, "c0ffee");
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(110u16, 30u16)));
        self.pump();
        self
    }
}

#[test]
fn the_list_is_in_the_plugins_order_with_each_invites_state() {
    let w = world().open();
    let screen = w.screen();
    let at = |text: &str| {
        screen
            .find(text)
            .unwrap_or_else(|| panic!("{text:?} is not shown:\n{screen}"))
    };
    // The newest first, as the plugin gave them.
    assert!(
        at("21i3v9") < at("1jk") && at("1jk") < at("2bc") && at("2bc") < at("334"),
        "{screen}"
    );
    let open = w.line("21i3v9");
    assert!(
        open.starts_with("> 21i3v9")
            && open.contains("open")
            && open.contains("10 psi")
            && open.contains("2.5 psi")
            && open.contains("2026-12-17"),
        "{open}"
    );
    assert!(
        w.line("1jk").contains("used") && w.line("1jk").contains("@bob"),
        "{screen}"
    );
    assert!(
        w.line("1jk").contains("for Mom") && !w.line("2bc").contains(" for "),
        "{screen}"
    );
    assert!(
        w.line("2bc").contains("expired") && w.line("2bc").contains("can be taken back"),
        "{screen}"
    );
    assert!(
        w.line("334").contains("cancelled") && !w.line("334").contains("can be taken back"),
        "{screen}"
    );
    // No link and no secret on the list.
    assert!(!screen.contains("c2VjcmV0"), "{screen}");
}

#[test]
fn one_invite_is_shown_in_full_with_its_link() {
    let mut w = world().open();
    w.key("Enter");
    let screen = w.flat();
    assert!(screen.contains("Invite 21i3v9"), "{screen}");
    for part in [
        "State open",
        "Fuel 10 psi",
        "Gift 2.5 psi",
        "Made nobody yet",
        "Runs out 2026-12-17 14:05 UTC",
        "Take back nothing to take back",
        "Open: nobody has used it yet.",
    ] {
        assert!(screen.contains(part), "{part:?}: {screen}");
    }
    // The link, whole and on one line, as the page builds it.
    assert_eq!(
        w.line("/i/").trim(),
        page_link(123456789, "c2VjcmV0LW9mLWEtbGluaw")
    );
    assert!(screen.contains(LINK_NOTE), "{screen}");
    // Showing asks nothing.
    assert!(w.commands().is_empty());

    // The one that was used: who it made, and the favor on record.
    w.key("Esc");
    w.key("Down");
    w.key("Enter");
    let screen = w.flat();
    assert!(
        screen.contains("Invite 1jk")
            && screen.contains("State used")
            && screen.contains("Made @bob"),
        "{screen}"
    );
    assert!(
        screen.contains("Made @bob. A favor is on record.") && !screen.contains("125000"),
        "{screen}"
    );
    // (Who it was for, where this device has the inviter's note, and what Contacts said.)
    assert!(
        screen.contains("For Mom (your note, kept on this device)")
            && screen.contains("Contacts @bob is one of your contacts"),
        "{screen}"
    );
    assert!(!screen.contains("/i/"), "{screen}");

    // The one that ran out.
    w.key("Esc");
    w.key("Down");
    w.key("Enter");
    let screen = w.flat();
    assert!(screen.contains("Ran out 2026-12-17 14:05 UTC"), "{screen}");
    assert!(
        screen.contains("State expired")
            && screen.contains("Take back yes: t takes its fuel and gift back"),
        "{screen}"
    );
    assert!(
        screen.contains("Ran out unused. Its fuel and gift can be taken back."),
        "{screen}"
    );
}

#[test]
fn an_open_invite_of_another_device_has_no_link_here() {
    let mut w = World {
        quote: quote("0", "0"),
        invites: vec![invite(77, "open")],
        ..World::default()
    }
    .open();
    w.key("Enter");
    let screen = w.flat();
    assert!(
        screen.contains("Its link was made on another device, so it cannot be shown here."),
        "{screen}"
    );
    assert!(!screen.contains("/i/"), "{screen}");
}

/// The third screen with 10 of fuel and 2.5 of gift typed.
fn typed(mut w: World) -> World {
    w.key("n");
    w.type_in("10");
    w.key("Tab");
    w.type_in("2.5");
    w
}

/// The making screen says what the new account is given and PROMISES NO
/// FAVOR. Whether one is recorded is the network's (it keeps favors or it
/// does not) and this view is not told; on a network with no `favor`
/// service, which the base system is, the promise was untrue.
///
/// (The fault: "put on record as a favor when the account is made" said
/// of every invite.)
#[test]
fn making_promises_no_favor() {
    let w = typed(world().open());
    let screen = w.flat();
    assert!(
        screen.contains("They are given 12.5 psi: the fuel and the gift."),
        "{screen}"
    );
    assert!(!screen.to_lowercase().contains("favor"), "{screen}");
}

#[test]
fn making_shows_what_it_takes_and_then_the_link() {
    let mut w = typed(world().open());
    // The quote before anything is asked: the cost, the deposit, the true total.
    let screen = w.flat();
    assert!(screen.contains("The network takes 1.0224 psi"), "{screen}");
    assert!(screen.contains("They are given 12.5 psi"), "{screen}");
    assert!(screen.contains("Your invite deposit 0 psi"), "{screen}");
    assert!(
        screen.contains("Total 13.5224 psi: from your wallet, in one approval."),
        "{screen}"
    );
    assert!(w.commands().is_empty());

    w.key("Enter");
    assert_eq!(w.commands(), ["create", "quote", "invites"]);
    let a = psio::from_pssz::<args::create>(&w.last("create").body).unwrap();
    assert_eq!(
        (a.fuel.as_str(), a.gift.as_str(), a.back.as_str()),
        ("10", "2.5", "")
    );
    assert!(a.id != 0);

    // What the plugin was handed is an invite's material, as the page's
    // `make()` has it: the secret is 16 bytes, it opens the sealed key
    // (12 bytes of nonce first), the key is a P-256 key in PKCS#8, and the
    // fingerprint is the SHA-256 of its public half (DER).
    let (secret, sealed) = (unb64(&a.secret), unb64(&a.sealed));
    assert_eq!(secret.len(), 16);
    let pkcs8 = Aes128Gcm::new_from_slice(&secret)
        .unwrap()
        .decrypt(Nonce::from_slice(&sealed[..12]), &sealed[12..])
        .expect("the secret opens the key");
    let key = p256::SecretKey::from_pkcs8_der(&pkcs8).expect("a P-256 key");
    let spki = key.public_key().to_public_key_der().unwrap();
    assert_eq!(
        a.fingerprint,
        Sha256::digest(spki.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );

    // The plugin's sentence, and the link the page would build of the same id and secret.
    let screen = w.flat();
    assert!(screen.contains(READY), "{screen}");
    assert_eq!(w.line("/i/").trim(), page_link(a.id, &a.secret));
    assert!(
        screen.contains(&format!("Invite {}", base36(a.id))) && screen.contains("State open"),
        "{screen}"
    );
    // It is the first of the list now, and chosen there.
    w.key("Esc");
    assert!(w.line(&base36(a.id)).starts_with('>'), "{}", w.screen());
}

#[test]
fn the_deposit_is_used_first_and_the_screen_says_from_where() {
    let mut w = World {
        quote: quote("5", "50000"),
        ..World::default()
    }
    .open();
    w = typed(w);
    let screen = w.flat();
    assert!(
        screen.contains(
            "Total 13.5224 psi: 5 psi from your invite deposit, 8.5224 psi from your wallet."
        ),
        "{screen}"
    );
}

#[test]
fn a_deposit_that_covers_it_all_asks_the_wallet_for_nothing() {
    let w = typed(
        World {
            quote: quote("100", "1000000"),
            ..World::default()
        }
        .open(),
    );
    assert!(w.flat().contains("Your invite deposit 100 psi: what invites you cancelled or took back returned. It is used first."), "{}", w.screen());
    assert!(
        w.flat()
            .contains("Total 13.5224 psi: from your invite deposit."),
        "{}",
        w.screen()
    );
}

#[test]
fn the_link_is_shown_even_if_the_list_cannot_be_read_again() {
    let mut w = typed(world().open());
    w.refuse = Some(("invites", "the node did not answer"));
    w.key("Enter");
    let a = psio::from_pssz::<args::create>(&w.last("create").body).unwrap();
    assert_eq!(w.line("/i/").trim(), page_link(a.id, &a.secret));
    assert!(
        w.flat().contains("the node did not answer"),
        "{}",
        w.screen()
    );
}

#[test]
fn what_is_not_an_amount_asks_nothing() {
    let mut w = world().open();
    w.key("n");
    w.key("Enter");
    assert!(
        w.flat()
            .contains("An amount is digits, with at most 4 decimal places."),
        "{}",
        w.screen()
    );
    w.type_in("0");
    w.key("Tab");
    w.type_in("0");
    w.key("Enter");
    assert!(
        w.flat().contains("An invite gives fuel, a gift, or both."),
        "{}",
        w.screen()
    );
    w.type_in(".00001");
    w.key("Enter");
    assert!(w.commands().is_empty());
}

#[test]
fn when_the_wallet_must_ask_first_the_screen_says_so_in_its_words_and_what_to_do() {
    let mut w = typed(world().open());
    w.refuse = Some(("create", WALLET_ASKS));
    w.key("Enter");
    let screen = w.flat();
    assert!(
        screen.contains("Your wallet has to ask you first: approve this payment in your wallet."),
        "{screen}"
    );
    assert!(screen.contains(DECIDE_IN_WALLET), "{screen}");
    // The request's id is the wallet's business, and no invite was made: no link.
    assert!(
        !screen.contains("0123456789abcdef") && !screen.contains("/i/"),
        "{screen}"
    );
    let first = w.last("create").body.clone();

    // Decided in the Wallet: Enter again asks again, the same invite.
    w.refuse = None;
    w.asked.clear();
    w.key("Enter");
    assert_eq!(w.commands(), ["create", "quote", "invites"]);
    assert_eq!(w.last("create").body, first);
    let a = psio::from_pssz::<args::create>(&first).unwrap();
    assert!(w.flat().contains(READY), "{}", w.screen());
    assert_eq!(w.line("/i/").trim(), page_link(a.id, &a.secret));
}

#[test]
fn other_amounts_after_the_wallet_asked_are_another_invite() {
    let mut w = typed(world().open());
    w.refuse = Some(("create", WALLET_ASKS));
    w.key("Enter");
    let first = psio::from_pssz::<args::create>(&w.last("create").body).unwrap();
    w.key("Backspace");
    w.key("Enter");
    let second = psio::from_pssz::<args::create>(&w.last("create").body).unwrap();
    assert_eq!(second.gift, "2.");
    assert!(
        second.id != first.id
            && second.secret != first.secret
            && second.sealed != first.sealed
            && second.fingerprint != first.fingerprint
    );
}

#[test]
fn a_refusal_is_said_in_the_plugins_sentence() {
    let mut w = typed(world().open());
    w.refuse = Some((
        "create",
        "declined: You declined the payment in your wallet. No invite was made.",
    ));
    w.key("Enter");
    let screen = w.flat();
    assert!(
        screen.contains("You declined the payment in your wallet. No invite was made.")
            && !screen.contains("/i/"),
        "{screen}"
    );
}

#[test]
fn cancelling_is_asked_once_more_and_shows_the_plugins_sentence() {
    let mut w = world().open();
    w.key("c");
    assert!(
        w.flat()
            .contains("Cancel invite 21i3v9? Its link stops working"),
        "{}",
        w.screen()
    );
    assert!(w.commands().is_empty());
    // Any other key: not cancelled.
    w.key("x");
    assert!(w.flat().contains("Not cancelled."), "{}", w.screen());
    w.key("y");
    assert!(w.commands().is_empty());

    w.key("c");
    w.key("y");
    assert_eq!(w.commands(), ["cancel", "quote", "invites"]);
    assert_eq!(
        psio::from_pssz::<args::cancel>(&w.last("cancel").body)
            .unwrap()
            .id,
        123456789
    );
    assert!(w.flat().contains(CANCELLED), "{}", w.screen());
    assert!(w.line("21i3v9").contains("cancelled"), "{}", w.screen());

    // What is not open is not cancelled.
    w.asked.clear();
    w.key("c");
    assert!(
        w.flat().contains("Only an open invite can be cancelled."),
        "{}",
        w.screen()
    );
    assert!(w.commands().is_empty());
}

#[test]
fn an_invite_is_cancelled_from_its_own_screen_too() {
    let mut w = world().open();
    w.key("Enter");
    w.key("c");
    w.key("y");
    assert_eq!(w.commands(), ["cancel", "quote", "invites"]);
    let screen = w.flat();
    // Its link opens nothing any more, and is gone from the screen.
    assert!(
        screen.contains("State cancelled") && screen.contains(CANCELLED) && !screen.contains("/i/"),
        "{screen}"
    );
}

#[test]
fn what_ran_out_is_taken_back() {
    let mut w = world().open();
    // The open one: not yet.
    w.key("t");
    assert!(
        w.flat().contains("This invite has not run out yet."),
        "{}",
        w.screen()
    );
    assert!(w.commands().is_empty());
    w.key("Down");
    w.key("Down");
    w.key("t");
    assert_eq!(w.commands(), ["reclaim", "quote", "invites"]);
    assert_eq!(
        psio::from_pssz::<args::reclaim>(&w.last("reclaim").body)
            .unwrap()
            .id,
        3000
    );
    assert!(w.flat().contains(RECLAIMED), "{}", w.screen());
    assert!(
        !w.line("2bc").contains("can be taken back"),
        "{}",
        w.screen()
    );
}

#[test]
fn a_press_on_a_row_chooses_it_and_a_second_shows_it() {
    let mut w = world().open();
    // The rows can be pointed at: the client turns a press into the row's key.
    let frame = w.frame.as_ref().unwrap();
    assert_eq!(frame.hit_at(3, 6), Some("row:1"));
    w.key("row:1");
    assert!(w.line("1jk").starts_with('>'), "{}", w.screen());
    w.key("row:1");
    assert!(w.flat().contains("Invite 1jk"), "{}", w.screen());
}

#[test]
fn esc_on_the_list_leaves() {
    let mut w = world().open();
    w.key("Esc");
    assert!(w.asked.iter().any(|e| e.to == HOST && e.method == "quit"));
}
