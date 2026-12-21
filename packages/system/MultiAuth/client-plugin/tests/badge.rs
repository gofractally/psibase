//! SHARED ACCOUNTS' BADGE (`badge`, `badge_changed`; the form is
//! `psibase_client_plugin::badge`), against the played host of the live
//! tests: a node that holds shared accounts as the service records them and
//! says the service's events. No node and no broker.
//!
//! What is held to:
//!
//! - the count is of what waits for the signed-in account's OWN word: the
//!   open proposals it may approve, short of their approvals, that it has
//!   neither approved nor rejected, and the invites to it; with one notice
//!   for each;
//! - it moves with the service's events while no view is open, and by what
//!   the chain says the person did, and the views are told only a value
//!   that differs;
//! - it is answered to the app's own view, and an account is never told or
//!   answered another's;
//! - a proposal that can no longer be approved waits for nobody: one whose
//!   `expires` is at or before the chain's time as the subscription's
//!   updates said it, with no clock read and nothing more followed.
//!
//! EVERY SCENE IS PLAYED TWICE ([`both`]): by an account whose number
//! gives its name back, and by one whose name is hashed, which the node
//! says as the text of its number and the host by its name.

mod common;

use auth_multi_client_plugin::__dispatcher as plugin;
use common::{said as said_by_the_node, Host, Node, APP, VIEW};
use psibase_client_plugin::badge::{Badge, Notice};
use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::kind;
use psibase_client_plugin::rt::testing as broker;

const READABLE: &str = "alice";
const HASHED: &str = "tkbznonku";
/// A shared account whose name is hashed, and is a name the page's address takes.
const TEAM: &str = "our-team-of-2026-treasur";

/// A method whose name does not fit its number: the service says it as `#` and the digits of a hash.
const LONG_METHOD: &str = "setTheVotingPolicyOfEveryMember";

const OWN_PAGE: &str = "this is for the shared account's own page";
const INVITED: &str = "You are invited to this shared account";
const CREDIT: &str = "tokens · credit";

/// The scene, once for each name: each in a thread of its own (a plugin as new).
fn both(scene: fn(&str)) {
    for user in [READABLE, HASHED] {
        if let Err(panic) = std::thread::spawn(move || scene(user)).join() {
            std::panic::resume_unwind(panic);
        }
    }
}

fn number(name: &str) -> u64 {
    psibase::AccountNumber::from_exact(name).unwrap().value
}

/// larimerllc: the person, bob and carol approve, 2 of 3 (3 for a change of
/// control); dave may view, erin may propose. Open: 31, erin's, which
/// nobody approved, and 32, bob's with bob's approval, a change of control.
fn office(user: &str) -> Node {
    let mut node = Node::default();
    node.block = 40;
    node.reader = user.to_string();
    node.set_record(
        "larimerllc",
        &[
            (user, 3),
            ("bob", 3),
            ("carol", 3),
            ("dave", 1),
            ("erin", 2),
        ],
        2,
        3,
    );
    node.propose("larimerllc", "erin", "new chairs", &[("tokens", "credit")]);
    node.propose(
        "larimerllc",
        "bob",
        "carol may only view",
        &[("tokens", "credit"), ("auth-multi", "setRecord")],
    );
    node
}

/// The notice of a proposal of `account`.
fn proposal(id: u64, account: &str, text: &str) -> Notice {
    Notice {
        id,
        title: account.to_string(),
        text: text.to_string(),
        path: format!("/#/{account}/waiting/{id}"),
        at: 0,
    }
}

/// The notice of the invite of `account`.
fn invite(account: &str) -> Notice {
    Notice {
        id: (1 << 63) | number(account),
        title: account.to_string(),
        text: INVITED.to_string(),
        path: "/new.html".to_string(),
        at: 0,
    }
}

fn erins() -> Notice {
    proposal(31, "larimerllc", CREDIT)
}

fn bobs() -> Notice {
    proposal(
        32,
        "larimerllc",
        "2 actions: tokens · credit; auth-multi · setRecord",
    )
}

fn badge(notices: Vec<Notice>) -> Badge {
    Badge {
        count: notices.len() as u32,
        notices,
    }
}

/// The badges the views were told since last asked, in order.
fn told(host: &mut Host) -> Vec<Badge> {
    host.serve();
    host.events.clear();
    std::mem::take(&mut host.told_whole)
        .into_iter()
        .filter(|(event, _)| event == "badge_changed")
        .map(|(_, body)| psio::from_pssz::<(Badge,)>(&body).unwrap().0)
        .collect()
}

/// `from`, on a chain of requests that `origin`'s view started, asks the
/// badge: the answer, if one has come.
fn asked_by(host: &mut Host, from: &str, origin: &str) -> Option<Result<Badge, String>> {
    let request = host.send(origin, from, "badge", psio::to_pssz(&()));
    host.reply(request)
        .map(|answer| answer.map(|bytes| psio::from_pssz::<Badge>(&bytes).unwrap()))
}

/// The app's own view asks the badge.
fn asked(host: &mut Host) -> Result<Badge, String> {
    asked_by(host, VIEW, APP).expect("an answer")
}

/// The host signs `user` in, in the same instance.
fn sign_in(host: &mut Host, user: &str) {
    broker::login(plugin, user, APP, "c0ffee");
    host.user = user.to_string();
    host.serve();
}

/// What the plugin had the host do for it: (reads, subscriptions, plain queries).
fn asked_of_the_host(host: &Host) -> (usize, usize, usize) {
    (
        host.reads.len(),
        host.subscriptions.len(),
        host.queries.len(),
    )
}

#[test]
fn what_waits_for_the_accounts_own_word_is_counted_and_each_is_said() {
    both(|user| {
        let mut host = Host::start_with(office(user), user, false);
        // Signed in, and no view has asked: the views are told the account's first value, whole.
        let whole = badge(vec![bobs(), erins()]);
        assert_eq!(told(&mut host), [whole.clone()]);
        // Asked by the app's own view: the same, and what was said is not said again.
        assert_eq!((asked(&mut host), told(&mut host)), (Ok(whole), vec![]));
        // It is made from what the plugin follows already: the one subscription, and nothing asked beside it.
        assert_eq!(asked_of_the_host(&host), (0, 1, 0));
    });
}

/// Every caller that is not one of the app's own views, as (the sender, the app whose view began it).
const OTHERS: [(&str, &str); 7] = [
    ("shop", "shop"),
    ("shop", APP),
    ("shop/view", "shop"),
    ("home/view", "home"),
    (APP, APP),
    (APP, "shop"),
    (HOST, APP),
];

/// The callers of [`OTHERS`] that were not refused, at once, by the rule of this plugin's own page.
fn not_refused(host: &mut Host) -> Vec<String> {
    OTHERS
        .iter()
        .filter(|(from, origin)| asked_by(host, from, origin) != Some(Err(OWN_PAGE.to_string())))
        .map(|(from, origin)| format!("{from} of {origin}"))
        .collect()
}

#[test]
fn it_is_answered_to_the_apps_own_view_and_to_nobody_else() {
    both(|user| {
        let mut host = Host::start_with(office(user), user, false);
        assert_eq!(not_refused(&mut host), Vec::<String>::new());
    });
}

#[test]
fn nothing_is_waited_for_on_behalf_of_another_caller_and_the_own_view_waits_for_what_is_read() {
    both(|user| {
        // (The subscription is not answered yet: whoever has the plugin read for them waits for it.)
        let mut host = Host::start_with(office(user), user, true);
        assert_eq!(not_refused(&mut host), Vec::<String>::new());
        // The app's own view waits for what the subscription says, and is answered from it.
        assert_eq!(asked_by(&mut host, VIEW, APP), None);
        host.answer_subscription();
        assert_eq!(asked(&mut host), Ok(badge(vec![bobs(), erins()])));
    });
}

#[test]
fn nothing_is_read_to_say_a_badge_where_the_subscription_says_nothing() {
    both(|user| {
        let mut host = Host::start_with(office(user), user, true);
        host.end_subscription(kind::LOST);
        // Nothing is held of the account, and nothing is read for a badge: no view is told one.
        assert_eq!(
            (told(&mut host), asked_of_the_host(&host)),
            (vec![], (0, 1, 0))
        );
        // The app's own view asks: the events are asked for again, and it waits for their answer.
        let request = host.send(APP, VIEW, "badge", psio::to_pssz(&()));
        assert_eq!(
            (host.reply(request), asked_of_the_host(&host)),
            (None, (0, 2, 0))
        );
        // The answer comes: the view is answered the value, and what it was answered it is not told again.
        host.answer_subscription();
        let answered = host
            .reply(request)
            .map(|answer| answer.map(|bytes| psio::from_pssz::<Badge>(&bytes).unwrap()));
        assert_eq!(
            (answered, told(&mut host)),
            (Some(Ok(badge(vec![bobs(), erins()]))), vec![])
        );
    });
}

#[test]
fn another_account_is_told_and_answered_its_own_and_never_the_one_before() {
    both(|user| {
        // (bob and carol have an account the person is no member of, and carol proposed there.)
        let mut node = office(user);
        node.set_record("bobsteam", &[("bob", 3), ("carol", 3)], 2, 2);
        let (theirs, _) = node.propose("bobsteam", "carol", "a van", &[("tokens", "credit")]);
        let mut host = Host::start_with(node, user, false);
        let first = badge(vec![bobs(), erins()]);
        assert_eq!(told(&mut host), [first]);
        // bob is signed in, in the same instance (no host does that today: the played one does). bob is
        // told bob's own, made from what is read for bob: carol's in their account, and erin's, which
        // waits for bob too; bob's own carries bob's approval. Asked, bob is answered the same, and is
        // not told it again.
        sign_in(&mut host, "bob");
        let bobs_own = badge(vec![proposal(theirs, "bobsteam", CREDIT), erins()]);
        assert_eq!(
            (told(&mut host), asked(&mut host), told(&mut host)),
            (vec![bobs_own.clone()], Ok(bobs_own), vec![])
        );
        // dave may only view: nothing waits for dave, and that is dave's first value.
        sign_in(&mut host, "dave");
        assert_eq!(told(&mut host), [badge(vec![])]);
    });
}

#[test]
fn it_moves_with_the_services_events_with_no_view_open_and_is_told_only_when_it_differs() {
    both(|user| {
        let mut host = Host::start_with(office(user), user, false);
        told(&mut host);
        // carol proposes: the service's event of it is all that comes, and it is the newest.
        let (carols, events) =
            host.node
                .propose("larimerllc", "carol", "a desk", &[("tokens", "credit")]);
        host.block(events);
        let carols = proposal(carols, "larimerllc", CREDIT);
        assert_eq!(
            told(&mut host),
            [badge(vec![carols.clone(), bobs(), erins()])]
        );
        // Somebody is invited to the account: the picture is another, what waits for the person is not.
        let events = host
            .node
            .invite_members("larimerllc", &[("frank", 1)], "bob");
        host.block(events);
        assert_eq!(told(&mut host), []);
        // bob approves carol's: it has its two approvals and only waits to be sent, which is nobody's own.
        let events = host.node.approve(carols.id, "bob");
        host.block(events);
        assert_eq!(told(&mut host), [badge(vec![bobs(), erins()])]);
        // erin withdraws hers: it is gone.
        let events = host.node.close(31, 4, "erin");
        host.block(events);
        assert_eq!(told(&mut host), [badge(vec![bobs()])]);
        // The person's level is lowered to view: bob's is not theirs to approve any more.
        let events = host.node.set_record(
            "larimerllc",
            &[
                (user, 1),
                ("bob", 3),
                ("carol", 3),
                ("dave", 1),
                ("erin", 2),
            ],
            2,
            2,
        );
        host.block(events);
        assert_eq!(told(&mut host), [badge(vec![])]);
        // Nothing was read for any of it.
        assert_eq!(asked_of_the_host(&host), (0, 1, 0));
    });
}

#[test]
fn it_clears_when_the_chain_says_the_person_approved() {
    both(|user| {
        let mut host = Host::start_with(office(user), user, false);
        host.hold_transactions = true;
        told(&mut host);
        // The person approves erin's here. Until the chain says so it waits for them.
        host.approve(31);
        assert_eq!(
            (told(&mut host), asked(&mut host)),
            (vec![], Ok(badge(vec![bobs(), erins()])))
        );
        // The chain applied it: one approval of the two it needs, and it is theirs.
        host.node.approve(31, user);
        host.applied();
        assert_eq!(told(&mut host), [badge(vec![bobs()])]);
    });
}

#[test]
fn it_clears_when_the_chain_says_the_person_rejected_and_stays_so_when_they_approve_after_all() {
    both(|user| {
        let mut host = Host::start_with(office(user), user, false);
        told(&mut host);
        // The person rejects erin's (in their terminal): it stays open, two others can still approve it.
        let events = host.node.reject(31, user);
        host.block(events);
        assert_eq!(told(&mut host), [badge(vec![bobs()])]);
        // They approve it after all: their one approval of two. They have said their word: nothing is told.
        let events = host.node.approve(31, user);
        host.block(events);
        assert_eq!(told(&mut host), []);
    });
}

#[test]
fn an_invite_waits_from_when_it_is_made_until_the_chain_says_it_ended() {
    both(|user| {
        let mut node = office(user);
        node.set_record("zzteam123", &[("bob", 3), ("carol", 3)], 2, 2);
        node.set_record(TEAM, &[("carol", 3)], 1, 1);
        let (vans, _) = node.propose("zzteam123", "carol", "a van", &[("tokens", "credit")]);
        let mut host = Host::start_with(node, user, false);
        host.hold_transactions = true;
        assert_eq!(told(&mut host), [badge(vec![bobs(), erins()])]);
        // bob invites the person to zzteam123, carol to the team (whose name is hashed): one notice each, of
        // the account that invites, by its name.
        let events = host.node.invite_members("zzteam123", &[(user, 3)], "bob");
        host.block(events);
        assert_eq!(
            told(&mut host),
            [badge(vec![invite("zzteam123"), bobs(), erins()])]
        );
        let events = host.node.invite_members(TEAM, &[(user, 1)], "carol");
        host.block(events);
        let (zz, team) = (invite("zzteam123"), invite(TEAM));
        let invites = if zz.id > team.id {
            vec![zz.clone(), team]
        } else {
            vec![team, zz.clone()]
        };
        assert_eq!(
            told(&mut host),
            [badge([invites, vec![bobs(), erins()]].concat())]
        );
        // carol takes hers back: the chain's event of it is all that comes.
        let events = host.node.end_invite(TEAM, user, 3);
        host.block(events);
        assert_eq!(told(&mut host), [badge(vec![zz, bobs(), erins()])]);
        // The person accepts bob's here. Until the chain says so the invite waits.
        host.answer_invite("zzteam123", true);
        assert_eq!(told(&mut host), []);
        // The chain applied it. They are a member of an account of which nothing was held: it is read, once,
        // and carol's proposal there waits for them too.
        host.node.accept_invite("zzteam123", user);
        host.applied();
        assert_eq!(
            told(&mut host),
            [badge(vec![
                proposal(vans, "zzteam123", CREDIT),
                bobs(),
                erins()
            ])]
        );
        assert_eq!(asked_of_the_host(&host), (1, 1, 0));
    });
}

#[test]
fn an_invite_the_person_declines_waits_no_more_once_the_chain_says_so() {
    both(|user| {
        let mut node = office(user);
        node.set_record("yyteam456", &[("carol", 3)], 1, 1);
        node.invite_members("yyteam456", &[(user, 1)], "carol");
        let mut host = Host::start_with(node, user, false);
        host.hold_transactions = true;
        // (Read with the rest, as the plugin starts.)
        assert_eq!(
            told(&mut host),
            [badge(vec![invite("yyteam456"), bobs(), erins()])]
        );
        host.answer_invite("yyteam456", false);
        assert_eq!(told(&mut host), []);
        host.node.end_invite("yyteam456", user, 2);
        host.applied();
        assert_eq!(told(&mut host), [badge(vec![bobs(), erins()])]);
        // Nothing is read for an invite that was declined.
        assert_eq!(asked_of_the_host(&host), (0, 1, 0));
    });
}

#[test]
fn the_notices_are_the_eight_newest_and_an_account_is_said_by_its_name() {
    both(|user| {
        let mut node = Node::default();
        node.block = 40;
        node.reader = user.to_string();
        node.set_record(TEAM, &[(user, 3), ("bob", 3)], 2, 2);
        for _ in 0..9 {
            node.propose(TEAM, "bob", "", &[("tokens", "credit")]);
        }
        // (A method whose name its number does not give back is said by its service alone.)
        assert!(psibase::MethodNumber::from(LONG_METHOD)
            .to_string()
            .starts_with('#'));
        node.propose(TEAM, "bob", "", &[("union-vote", LONG_METHOD)]);
        let mut host = Host::start_with(node, user, false);
        let said = told(&mut host);
        assert_eq!(said.len(), 1);
        // Ten wait; the eight newest are said, the newest first.
        assert_eq!(said[0].count, 10);
        assert_eq!(
            said[0].notices.iter().map(|n| n.id).collect::<Vec<_>>(),
            [40, 39, 38, 37, 36, 35, 34, 33]
        );
        // The account by its NAME (the node says it as the text of its number), in the title and in the address.
        assert_eq!(said[0].notices[0], proposal(40, TEAM, "union-vote"));
        assert_eq!(said[0].notices[1], proposal(39, TEAM, CREDIT));
        // The host was asked for that one name, once.
        assert_eq!(host.name_calls, [vec![number(TEAM)]]);
    });
}

#[test]
fn an_account_the_host_cannot_name_is_said_as_the_text_of_its_number_and_opens_the_apps_front() {
    both(|user| {
        let mut node = Node::default();
        node.block = 40;
        node.reader = user.to_string();
        node.unregistered = vec![TEAM.to_string()];
        node.set_record(TEAM, &[(user, 3), ("bob", 3)], 2, 2);
        node.propose(TEAM, "bob", "", &[("tokens", "credit")]);
        let mut host = Host::start_with(node, user, false);
        assert_eq!(
            told(&mut host),
            [badge(vec![Notice {
                id: 31,
                title: said_by_the_node(TEAM),
                text: CREDIT.to_string(),
                path: String::new(),
                at: 0,
            }])]
        );
    });
}

/// A chain time, in seconds, before every `expires` the played node gives by itself.
const T: u32 = 1_700_000_000;
const DAY: u32 = 86_400;

/// Proposal `id` of the node can be approved until `expires` (0: it says no time).
fn expiring(node: &mut Node, id: u64, expires: u32) {
    for account in node.accounts.values_mut() {
        for proposal in account.proposals.iter_mut().filter(|p| p.id == id) {
            proposal.expires = expires;
        }
    }
}

/// The office, where erin's can be approved until [`T`] and bob's a day longer.
fn office_until(user: &str) -> Node {
    let mut node = office(user);
    expiring(&mut node, 31, T);
    expiring(&mut node, 32, T + DAY);
    node
}

#[test]
fn a_proposal_past_its_expires_by_the_chains_time_waits_for_nobody() {
    both(|user| {
        let mut host = Host::start_with(office_until(user), user, false);
        // No update has said a time yet: nothing can be told to have expired, and both are counted.
        assert_eq!(told(&mut host), [badge(vec![bobs(), erins()])]);
        // The block a second before erin's can no longer be approved: nothing is another.
        host.block_at(T - 1, vec![]);
        assert_eq!(told(&mut host), []);
        // The block AT that time, with no event in it: the service takes no approval of erin's from now
        // on, so it waits for nobody. The views are told so.
        host.block_at(T, vec![]);
        assert_eq!(told(&mut host), [badge(vec![bobs()])]);
        // A later block: they were told once, and asked, the app's own view is answered the same.
        host.block_at(T + 50, vec![]);
        assert_eq!(
            (told(&mut host), asked(&mut host)),
            (vec![], Ok(badge(vec![bobs()])))
        );
        // A block of another fork, whose time is earlier: nothing comes back.
        host.block_at(T - 10, vec![]);
        assert_eq!(told(&mut host), []);
        // All of it from the one subscription the plugin had: nothing more was followed, nothing read.
        assert_eq!(asked_of_the_host(&host), (0, 1, 0));
    });
}

#[test]
fn a_proposal_that_says_no_expires_is_taken_out_by_no_time() {
    both(|user| {
        let mut node = office_until(user);
        expiring(&mut node, 31, 0);
        let mut host = Host::start_with(node, user, false);
        told(&mut host);
        // Long after bob's: bob's waits for nobody. Erin's says no time, and no time takes it out.
        host.block_at(T + 2 * DAY, vec![]);
        assert_eq!(told(&mut host), [badge(vec![erins()])]);
    });
}

#[test]
fn the_time_is_heard_with_the_events_of_its_block() {
    both(|user| {
        let mut host = Host::start_with(office_until(user), user, false);
        told(&mut host);
        // carol proposes in the block whose time takes erin's out: the views are told one value, of both.
        let (carols, events) =
            host.node
                .propose("larimerllc", "carol", "a desk", &[("tokens", "credit")]);
        host.block_at(T, events);
        assert_eq!(
            told(&mut host),
            [badge(vec![proposal(carols, "larimerllc", CREDIT), bobs()])]
        );
    });
}

#[test]
fn what_the_first_answer_holds_is_counted_by_the_time_its_update_says() {
    both(|user| {
        let mut host = Host::start_with(office_until(user), user, true);
        // The host knows the answer's block as the head, and says its time with it: erin's is past it.
        // The first value the views are told is without it.
        host.answer_subscription_at(T);
        assert_eq!(told(&mut host), [badge(vec![bobs()])]);
    });
}

#[test]
fn the_time_heard_is_the_chains_and_stays_when_another_account_signs_in() {
    both(|user| {
        let mut host = Host::start_with(office_until(user), user, false);
        host.block_at(T, vec![]);
        told(&mut host);
        // bob is signed in, in the same instance (no host does that today). What is read for bob says
        // no time: erin's, which bob has not approved, is left out by the time heard before; bob's own
        // carries bob's approval. Nothing waits for bob.
        sign_in(&mut host, "bob");
        assert_eq!(told(&mut host), [badge(vec![])]);
    });
}
