//! ANOTHER ACCOUNT SIGNS IN WHILE A SEED IS OPEN. The seed is dropped there and then: its keys and
//! what was opened under them leave the plugin's memory, and nothing runs under them while the other
//! account is signed in. That account is as on a device whose seed is not open (its status, its
//! card), a knock is said to the account it came for, and every method that answers or changes an
//! account's chat data refuses it with `locked` until it opens its own seed. The first account,
//! signed in again, opens its seed as at a first use. No node and no broker: a host is played here
//! (`common`).
//!
//! NO HOST DOES THIS TODAY: an instance has one user for its whole life, and `login` is its first
//! message, sent once. The kit signs a second account into one instance (`Host::sign_in`) to hold the
//! plugin to its own guard.
//!
//! EVERY TEST IS PLAYED TWICE ([`both`]): the account whose seed is open has a name whose number
//! gives the name back, and one that is hashed. The accounts are told apart by their numbers.

mod common;

use chat_client_api::{ConvLine, OutAttachment, OutPicture, PeerOut, Presence, Status};
use common::{account, name, seed, Peer, Prepared, World, VIEW};
use psibase_client_plugin::card::Card;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};
use serde_json::json;

const READABLE: &str = "alice-4821";
const HASHED: &str = "alexandra-longname-4821";
const BOBBY: &str = "bobby-7302";
const CAROL: &str = "carol-5503";
/// An account that never opened Chat: the one that signs in over the open seed.
const DANA: &str = "dana-6614";
/// A connection's id, as the page gives one.
const CID: &str = "00000000000000a1";

/// How the plugin words an account: its number's own text.
fn worded(user: &str) -> String {
    name(account(user))
}

fn both(test: fn(&str)) {
    assert_eq!(worded(READABLE), READABLE);
    assert!(worded(HASHED).starts_with('#') && worded(HASHED) != HASHED);
    test(READABLE);
    test(HASHED);
}

/// The first account on its device, its seed open and its keys published: a conversation of two
/// with a line in it, and a group. THEN DANA SIGNS IN to the same instance.
struct Scene {
    me: Peer,
    _others: Vec<Peer>,
    /// The first account's status, before Dana signed in.
    first: Status,
    conv: String,
    line: String,
    group: String,
}

impl Scene {
    fn new(user: &str) -> Scene {
        let world = World::new();
        let me = world.member(user);
        let others = vec![world.member(BOBBY), world.member(CAROL)];
        world.account(DANA);
        let conv = me.open_dm(BOBBY);
        let line = me.send(&conv, "For my eyes");
        let group: String = me.call(
            "create_group",
            (
                "Club".to_string(),
                vec![BOBBY.to_string(), CAROL.to_string()],
                None::<OutPicture>,
            ),
        );
        world.settle(&[&me]);
        let first = me.status();
        me.on(|host| host.sign_in(DANA));
        Scene {
            me,
            _others: others,
            first,
            conv,
            line,
            group,
        }
    }

    /// What Chat's own view is answered, for the account that is signed in now.
    fn asked(&self, method: &'static str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.me.on(move |host| host.raw(method, body))
    }
}

/// One test a method: Dana asks, with what the first account would ask with, and is told `locked`.
macro_rules! locked {
    ($($method:ident: |$scene:ident| $arguments:expr;)*) => {
        mod to_another_account_it_is_locked {
            use super::*;
            $(
                #[test]
                fn $method() {
                    both(|user| {
                        let $scene = Scene::new(user);
                        let body = psio::to_pssz(&$arguments);
                        assert_eq!(
                            $scene.asked(stringify!($method), body).err().as_deref(),
                            Some("locked")
                        );
                    });
                }
            )*
        }
    };
}

locked! {
    publish_keys: |_s| ();
    sync: |_s| ();
    refresh: |_s| ();
    opened: |s| (s.conv.clone(),);
    conversations: |_s| (Page::first(5),);
    conversation: |s| (s.conv.clone(),);
    messages: |s| (s.conv.clone(), Page::last(5));
    attachment: |s| (s.conv.clone(), s.line.clone(), 0u32);
    send_text: |s| (s.conv.clone(), "Hi".to_string(), None::<String>, Vec::<OutAttachment>::new());
    react: |s| (s.conv.clone(), s.line.clone(), "+".to_string(), true);
    delete_for_me: |s| (s.conv.clone(), s.line.clone());
    mark_read: |s| (s.conv.clone(),);
    seen_at: |s| (s.conv.clone(), s.line.clone());
    set_draft: |s| (s.conv.clone(), "Half a li".to_string());
    retry: |s| (s.conv.clone(), s.line.clone());
    open_dm: |_s| (CAROL.to_string(),);
    create_group: |_s| ("Two".to_string(), vec![BOBBY.to_string()], None::<OutPicture>);
    add_members: |s| (s.group.clone(), vec![BOBBY.to_string()]);
    remove_members: |s| (s.group.clone(), vec![BOBBY.to_string()]);
    rename_group: |s| (s.group.clone(), "Hiking club".to_string());
    set_group_picture: |s| (s.group.clone(), vec![1u8, 2, 3], "image/png".to_string());
    remove_group_picture: |s| (s.group.clone(),);
    group_picture: |s| (s.group.clone(),);
    leave_group: |s| (s.group.clone(),);
    accept_request: |s| (s.conv.clone(),);
    decline_request: |s| (s.conv.clone(),);
    acknowledge_safety: |s| (s.conv.clone(),);
    people: |_s| (String::new(),);
    people_in_contacts: |_s| ("bob".to_string(),);
    typing: |s| (s.conv.clone(), true);
    rtc_local: |_s| (CID.to_string(), "v=0".to_string());
    rtc_open: |_s| (CID.to_string(), vec![1u8; 32], vec![2u8; 32]);
    rtc_frame: |_s| (CID.to_string(), vec![0u8; 8]);
    rtc_closed: |_s| (CID.to_string(),);
    rtc_failed: |_s| (CID.to_string(),);
    knocks_out: |_s| ();
    knock_sent: |_s| (BOBBY.to_string(),);
    intro_state: |_s| (true,);
    presence: |_s| (vec![Presence { account: BOBBY.to_string(), online: true }],);
    channels: |_s| ();
}

#[test]
fn the_status_is_that_of_a_device_whose_seed_is_not_open() {
    both(|user| {
        let scene = Scene::new(user);
        // (What there was to tell: the first account's seed was open, its keys are on the chain.)
        assert_eq!(
            (
                scene.me.status(),
                scene.first.unlocked && scene.first.published
            ),
            (
                Status {
                    user: DANA.to_string(),
                    introducer: scene.first.introducer.clone(),
                    ..Status::default()
                },
                true
            )
        );
    });
}

#[test]
fn the_card_is_the_card_of_a_device_whose_seed_is_not_open() {
    both(|user| {
        let scene = Scene::new(user);
        let card = scene
            .me
            .on(|host| host.raw_from("www", "www", "card", psio::to_pssz(&())))
            .unwrap();
        let card: Card = psio::from_pssz(&card).unwrap();
        assert_eq!(
            (card.lines, card.notice),
            (
                vec!["Open Chat to read your messages".to_string()],
                String::new()
            )
        );
    });
}

/// The knock Carol's page is to send after she wrote to `to`, who has no chat key: as `peer_in` takes it.
fn knock_for(carol: &Peer, to: &str) -> (String, String, Vec<u8>) {
    let conv = carol.open_dm(to);
    carol.send(&conv, "Do you have Chat?");
    let out: Vec<PeerOut> = carol.call("knocks_out", ());
    (CAROL.to_string(), CID.to_string(), out[0].bytes.clone())
}

#[test]
fn a_knock_at_the_account_signed_in_is_noted_and_not_answered_with_the_keys_that_were_open() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        let carol = world.member(CAROL);
        world.account(DANA);
        let knock = knock_for(&carol, DANA);
        // Dana signs in on the first account's device, and her page hands the knock in. It is said to
        // her, and it is NOT ANSWERED: a welcome signed with the keys that were open here would say
        // that Dana has a chat key.
        me.on(|host| host.sign_in(DANA));
        // (A query of her page's is open: the knock is said by it too.)
        let field = Prepared::new("{ knocks }");
        let query = field.request("{}");
        let request = me.on(move |host| host.open("chat", VIEW, query));
        me.done("peer_in", knock);
        let welcomes = me.on(|host| {
            host.events
                .iter()
                .filter(|(name, _)| name == "peer_send")
                .count()
        });
        let said: Vec<Live> = me.on(move |host| host.items(request));
        assert_eq!(
            (
                me.call::<_, Vec<String>>("knocks", ()),
                said.last().map(|item| field.read(&item.answer)),
                welcomes
            ),
            (
                vec![worded(CAROL)],
                Some(json!({"data": {"knocks": [worded(CAROL)]}})),
                0
            )
        );

        // The first account signs in again: nobody knocked at it, and the open query says so.
        let owner = user.to_string();
        me.on(move |host| host.sign_in(&owner));
        let said: Vec<Live> = me.on(move |host| host.items(request));
        assert_eq!(
            (
                me.call::<_, Vec<String>>("knocks", ()),
                said.last().map(|item| field.read(&item.answer))
            ),
            (Vec::new(), Some(json!({"data": {"knocks": []}})))
        );
    });
}

#[test]
fn a_knock_is_said_to_the_account_it_came_for_and_is_kept_when_the_seed_is_dropped() {
    both(|user| {
        let world = World::new();
        // (The first account's seed is open and its keys are not on the chain yet: who writes to it knocks.)
        let me = world.device(user);
        let carol = world.member(CAROL);
        world.account(DANA);
        me.done("peer_in", knock_for(&carol, user));
        // Dana signs in: nobody knocked at her. The first account signs in again: its knock is still said.
        me.on(|host| host.sign_in(DANA));
        let danas: Vec<String> = me.call("knocks", ());
        let owner = user.to_string();
        me.on(move |host| host.sign_in(&owner));
        assert_eq!(
            (danas, me.call::<_, Vec<String>>("knocks", ())),
            (Vec::new(), vec![worded(CAROL)])
        );
    });
}

/// What `conversations` fails with, for the account that is signed in now.
fn refused(me: &Peer) -> Option<String> {
    me.try_call::<_, Connection<ConvLine>>("conversations", (Page::first(5),))
        .err()
}

#[test]
fn the_seed_is_dropped_when_another_account_signs_in() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        let bobby = world.member(BOBBY);
        world.account(DANA);
        let conv = me.open_dm(BOBBY);
        me.send(&conv, "For my eyes");
        world.settle(&[&me, &bobby]);

        // DANA SIGNS IN on the first account's device. A call of hers: locked.
        me.on(|host| host.sign_in(DANA));
        assert_eq!(refused(&me).as_deref(), Some("locked"));

        // THE FIRST ACCOUNT SIGNS IN AGAIN: its seed is not open. It opens it as at a first use.
        let owner = user.to_string();
        me.on(move |host| host.sign_in(&owner));
        assert_eq!(
            (me.status().unlocked, refused(&me)),
            (
                false,
                Some("locked: the chat seed has not been opened on this device yet".to_string())
            )
        );
    });
}

#[test]
fn nothing_is_taken_in_under_the_seed_that_was_open() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        let carol = world.member(CAROL);
        // (Dana has Chat, on a device of her own.)
        let _danas = world.member(DANA);
        me.on(|host| host.sign_in(DANA));

        // WHILE DANA IS SIGNED IN a mail comes for her, and the node sends this device its event. Nothing
        // takes it in under the seed that was open: no acknowledgement of it is owed here, and the page
        // is not asked to send one.
        let asked = me.on(|host| host.heard("sync_wanted"));
        let with_dana = carol.open_dm(DANA);
        carol.send(&with_dana, "For Dana");
        assert_eq!(
            me.on(|host| (host.pump(), host.heard("sync_wanted"))),
            (true, asked)
        );
    });
}

#[test]
fn an_unlock_that_another_accounts_sign_in_overtook_opens_nothing() {
    both(|user| {
        let world = World::new();
        world.account(user);
        world.account(DANA);
        let me = Peer::start(&world.chain, user, Store::default());
        // The first account's page asks for its seed to be opened. While the store is read for it,
        // Dana signs in: nothing is opened, for either of them.
        let owner = user.to_string();
        let opened = me.on(move |host| {
            host.sign_in_at_read = Some(DANA.to_string());
            host.raw("unlock", psio::to_pssz(&(seed(&owner),)))
        });
        assert_eq!(
            (opened.err(), me.status().unlocked),
            (Some("locked".to_string()), false)
        );
    });
}
