//! The registry of rooms on a test chain (ROOMS-DESIGN.md, section 12 step 1).
//!
//! THE REGISTRY ASKS NO ACCOUNT FOR KEYS: an account's keys in Chat derive
//! from the key roots it published (`key-roots`), which the clients read.
//! Nothing here names a key of an account, and no account of `people` or
//! `crowd` (tests.rs) has roots. (A LINK's key is the link's own, and is
//! made here.) An account somebody else names an admin or the new owner
//! must be an account of the network: that is all the chain asks of it.

use super::*;
use chat_wire::log::Kind;
use chat_wire::{history, permissions, rights};
use k256::ecdsa::signature::hazmat::PrehashSigner;

/// The network's own room.
const DEFAULT: &str = chat_wire::DEFAULT_ROOM;
const NO_ROOM: &str = "no such room";
const NO_ACCOUNT: &str = "no such account";
const OWNER_ONLY: &str = "the owner only";
const EVERYONE: &str = "everyone is in this room";
const DAY: i64 = 24 * 3600;

macro_rules! by {
    ($chain:expr, $who:expr) => {
        Wrapper::push_from(&$chain, $who)
    };
}

fn s(text: &str) -> String {
    text.to_string()
}

/// The words a refusal for want of `right` has.
fn needs(right: u32) -> String {
    format!("this needs the {} right", rights::word(right))
}

/// Asserts that the call was refused, with these words.
#[track_caller]
fn no<T>(result: Result<T, anyhow::Error>, words: &str) {
    let said = why(result);
    assert!(said.contains(words), "expected a refusal with {words:?}, got {said:?}");
}

/// A content id of the form Files gives (not of any file: the chain does not look).
fn picture(n: u8) -> Vec<u8> {
    let mut id = vec![n; PICTURE_LEN];
    id[..4].copy_from_slice(&[1, 0x55, 0x12, 0x20]);
    id
}

/// `who` makes the public room `name`, with a title and nothing else.
pub(super) fn create(chain: &Chain, who: AccountNumber, name: &str) -> Result<(), anyhow::Error> {
    by!(*chain, who).createRoom(s(name), format!("The {name} room"), String::new(), Vec::new(), 0, false, None).get()
}

fn create_private(chain: &Chain, who: AccountNumber, name: &str) -> Result<(), anyhow::Error> {
    by!(*chain, who).createRoom(s(name), format!("The {name} room"), String::new(), Vec::new(), 0, true, None).get()
}

fn join(chain: &Chain, who: AccountNumber, name: &str) -> Result<(), anyhow::Error> {
    by!(*chain, who).joinRoom(s(name)).get()
}

fn admin(chain: &Chain, by: AccountNumber, name: &str, account: AccountNumber, rights: u32) -> Result<(), anyhow::Error> {
    by!(*chain, by).setAdmin(s(name), account, rights, String::new()).get()
}

// What is in the tables.

fn in_room(name: &str) -> std::ops::RangeInclusive<(String, AccountNumber)> {
    (s(name), AccountNumber::MIN)..=(s(name), AccountNumber::MAX)
}

fn room_row(chain: &Chain, name: &str) -> Option<Room> {
    chain.open::<Room, RoomTable>().get_index_pk().get(&s(name))
}

fn room(chain: &Chain, name: &str) -> Room {
    room_row(chain, name).unwrap_or_else(|| panic!("no room {name}"))
}

fn admin_rows(chain: &Chain, name: &str) -> Vec<(AccountNumber, u32)> {
    chain.open::<Admin, AdminTable>().get_index_pk().range(in_room(name)).map(|row| (row.account, row.rights)).collect()
}

fn member_rows(chain: &Chain, name: &str) -> Vec<AccountNumber> {
    chain.open::<Member, MemberTable>().get_index_pk().range(in_room(name)).map(|row| row.account).collect()
}

fn ban_rows(chain: &Chain, name: &str) -> Vec<Ban> {
    chain.open::<Ban, BanTable>().get_index_pk().range(in_room(name)).collect()
}

fn banned_accounts(chain: &Chain, name: &str) -> Vec<AccountNumber> {
    ban_rows(chain, name).iter().map(|row| row.account).collect()
}

fn mute_rows(chain: &Chain, name: &str) -> Vec<Mute> {
    chain.open::<Mute, MuteTable>().get_index_pk().range(in_room(name)).collect()
}

fn request_rows(chain: &Chain, name: &str) -> Vec<Request> {
    chain.open::<Request, RequestTable>().get_index_pk().range(in_room(name)).collect()
}

fn link_rows(chain: &Chain, name: &str) -> Vec<Link> {
    chain.open::<Link, LinkTable>().get_index_pk().iter().filter(|row| row.room == name).collect()
}

fn link_row(chain: &Chain, name: &str, id: &[u8]) -> Link {
    chain.open::<Link, LinkTable>().get_index_pk().get(&(s(name), id.to_vec())).expect("the link")
}

fn log_rows(chain: &Chain, name: &str) -> Vec<LogEntry> {
    chain.open::<LogEntry, LogTable>().get_index_pk().range((s(name), 0)..=(s(name), u64::MAX)).collect()
}

/// The room's admin log as (kind, actor, subject, detail), oldest first.
fn logged(chain: &Chain, name: &str) -> Vec<(Kind, AccountNumber, Option<AccountNumber>, String)> {
    log_rows(chain, name).into_iter().map(|row| (Kind::of(row.kind).expect("a kind"), row.actor, row.subject, row.detail)).collect()
}

fn featured_names(chain: &Chain) -> Vec<String> {
    chain.open::<Featured, FeaturedTable>().get_index_pk().iter().map(|row| row.name).collect()
}

/// The open rooms other than the network's own, having checked that the
/// tables agree: each room's counts are its rows; the owner has no admin
/// row; of a public room every admin is a member, and it has one place in
/// the featured order; a private room and a closed one have none; nobody a
/// ban binds is a member, an admin or a requester; the log's rows are the
/// entries the room says it keeps, at most 1,024; and no row belongs to a
/// room that is not there.
pub(super) fn rooms_agree(chain: &Chain) -> Vec<Room> {
    let at = now(chain);
    let all: Vec<Room> = chain.open::<Room, RoomTable>().get_index_pk().iter().collect();
    assert!(all.windows(2).all(|pair| pair[0].name < pair[1].name), "the rooms in the order of their names");
    let mut places = Vec::new();
    for room in &all {
        let name = room.name.as_str();
        assert!(a_room_name(name));
        let members = member_rows(chain, name);
        let admins = admin_rows(chain, name);
        let bans = ban_rows(chain, name);
        assert_eq!(room.members as usize, members.len(), "{name}: members");
        assert_eq!(room.admins as usize, admins.len(), "{name}: admins");
        assert_eq!(room.bans as usize, bans.len(), "{name}: bans");
        assert!(room.admins <= MAX_ADMINS && admins.iter().all(|(account, rights)| *account != room.owner && *rights != 0 && *rights & !rights::ALL == 0), "{name}: admin rows");
        let entries = log_rows(chain, name);
        assert_eq!(entries.iter().map(|row| row.seq).collect::<Vec<_>>(), (room.log_first..room.log_next).collect::<Vec<_>>(), "{name}: the log");
        assert!(room.log_next - room.log_first <= MAX_LOG && entries.iter().all(|row| row.detail.len() <= MAX_DETAIL && Kind::of(row.kind).is_some()));
        if room.closed {
            continue;
        }
        if name == DEFAULT {
            assert!(!room.private && room.members == 0 && room.title.is_empty() && room.picture.is_empty() && room.owner == CHAT);
        } else if !room.private {
            assert!(members.contains(&room.owner), "{name}: the owner of a public room is a member");
            assert!(admins.iter().all(|(account, _)| members.contains(account)), "{name}: an admin of a public room is a member");
            places.push(crate::featured(room.members, room.created, name));
        }
        let requests: Vec<AccountNumber> = request_rows(chain, name).iter().map(|row| row.account).collect();
        for ban in bans.iter().filter(|ban| crate::binds(ban.until, at)) {
            assert!(ban.account != room.owner && !admins.iter().any(|(account, _)| *account == ban.account) && !requests.contains(&ban.account), "{name}: {} is banned", ban.account);
            assert!(room.private || !members.contains(&ban.account), "{name}: a banned member");
        }
        assert!(link_rows(chain, name).len() <= MAX_LINK_ROWS);
        assert!(room.private || !room.requests, "{name}: a public room takes no requests");
    }
    let there = |name: &String| all.iter().any(|room| &room.name == name);
    assert!(chain.open::<Admin, AdminTable>().get_index_pk().iter().all(|row| there(&row.room)), "an admin of no room");
    assert!(chain.open::<Member, MemberTable>().get_index_pk().iter().all(|row| there(&row.room)), "a member of no room");
    assert!(chain.open::<Ban, BanTable>().get_index_pk().iter().all(|row| there(&row.room)), "a ban of no room");
    assert!(chain.open::<Mute, MuteTable>().get_index_pk().iter().all(|row| there(&row.room)), "a mute of no room");
    assert!(chain.open::<Link, LinkTable>().get_index_pk().iter().all(|row| there(&row.room)), "a link of no room");
    assert!(chain.open::<Request, RequestTable>().get_index_pk().iter().all(|row| there(&row.room)), "a request of no room");
    assert!(chain.open::<LogEntry, LogTable>().get_index_pk().iter().all(|row| there(&row.room)), "a log entry of no room");
    places.sort_by_key(|place| (place.fewer, place.older, place.name.clone()));
    assert_eq!(chain.open::<Featured, FeaturedTable>().get_index_pk().iter().collect::<Vec<_>>(), places, "the featured order");
    all.into_iter().filter(|room| room.name != DEFAULT && !room.closed).collect()
}

// Links: a link's own key, and the signature that lets one account in.

fn link_key(n: u8) -> (k256::ecdsa::SigningKey, Vec<u8>) {
    let key = k256::ecdsa::SigningKey::from_slice(&[n; 32]).unwrap();
    let id = key.verifying_key().to_encoded_point(true).as_bytes().to_vec();
    assert_eq!(id.len(), LINK_ID_LEN);
    (key, id)
}

/// What the holder of a link's secret signs for `account` to come by it.
fn signed(key: &k256::ecdsa::SigningKey, name: &str, account: AccountNumber) -> Vec<u8> {
    let signature: k256::ecdsa::Signature = key.sign_prehash(&chat_wire::link_join_digest(name, account.value)).unwrap();
    signature.normalize_s().unwrap_or(signature).to_bytes().to_vec()
}

/// Text of the right form for a link's id that is no key of anybody.
fn fake_id(n: u8) -> Vec<u8> {
    let mut id = vec![n; LINK_ID_LEN];
    id[0] = 2;
    id
}

// Events.

fn hint(name: &str, kind: u8) -> (Audience, Event) {
    (Audience::Public, Event::RoomHint(events::RoomHint { name: s(name), kind }))
}

fn standing_event(name: &str, account: AccountNumber) -> (Audience, Event) {
    (readers(&[account]), Event::RoomStanding(events::RoomStanding { name: s(name), account: account.value }))
}

fn member_event(name: &str, account: AccountNumber, joined: bool, members: u32) -> (Audience, Event) {
    (Audience::Public, Event::RoomMember(events::RoomMember { name: s(name), account: account.value, joined, members }))
}

/// The event that tells a room's whole row.
fn changed(room: &Room) -> (Audience, Event) {
    let event = events::RoomChanged {
        name: room.name.clone(),
        present: true,
        title: room.title.clone(),
        description: room.description.clone(),
        picture: room.picture.clone(),
        accent: room.accent,
        owner: room.owner.value,
        private: room.private,
        announce: room.announce,
        slow: room.slow,
        timer: room.timer,
        keep_kind: room.keep_kind,
        keep_n: room.keep_n,
        newcomer_kind: room.newcomer_kind,
        newcomer_n: room.newcomer_n,
        requests: room.requests,
        defaults: room.defaults,
        invite: room.invite,
        epoch: room.epoch,
        created: room.created,
        keeper: room.keeper.map_or(0, |keeper| keeper.value),
        members: room.members,
        admins: room.admins,
        bans: room.bans,
    };
    (Audience::Public, Event::RoomChanged(event))
}

// Queries.

const ROOM_FIELDS: &str = "name title description picture accent owner private announce slow timer keepKind keepN newcomerKind newcomerN requests defaults invite epoch created members admins bans logFirst logNext keeper";
const STANDING_FIELDS: &str = "owner rights title member banned bannedUntil banReason mutedUntil requested";

/// One page of a list: its nodes (each with its cursor checked to be a
/// cursor), and its page info.
fn list_page(chain: &Chain, user: Option<AccountNumber>, field: &str, args: &str, fields: &str) -> (Vec<serde_json::Value>, serde_json::Value) {
    let args = if args.is_empty() { String::new() } else { format!("({args})") };
    let query = format!("query {{ {field}{args} {{ edges {{ cursor node {{ {fields} }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }} }}");
    let page = answer(chain, user, &query)[field].clone();
    let edges = page["edges"].as_array().unwrap();
    assert!(edges.iter().all(|edge| edge["cursor"].is_string()));
    (edges.iter().map(|edge| edge["node"].clone()).collect(), page["pageInfo"].clone())
}

/// A whole list, `size` rows at a time, following `hasNextPage`.
fn list(chain: &Chain, user: Option<AccountNumber>, field: &str, args: &str, fields: &str, size: usize) -> Vec<serde_json::Value> {
    let mut all = Vec::new();
    let mut after = String::new();
    for _ in 0..200 {
        let sep = if args.is_empty() { "" } else { ", " };
        let (rows, info) = list_page(chain, user, field, &format!("{args}{sep}first: {size}{after}"), fields);
        assert!(rows.len() <= size);
        all.extend(rows);
        if info["hasNextPage"] != true {
            return all;
        }
        after = format!(", after: \"{}\"", info["endCursor"].as_str().unwrap());
    }
    panic!("a list without an end");
}

fn texts(rows: &[serde_json::Value], field: &str) -> Vec<String> {
    rows.iter().map(|row| row[field].as_str().unwrap().to_string()).collect()
}

fn names_of(accounts: &[AccountNumber]) -> Vec<String> {
    accounts.iter().map(|account| account.to_string()).collect()
}

/// A room as the queries give it, from its row.
fn room_json(room: &Room) -> serde_json::Value {
    serde_json::json!({
        "name": room.name, "title": room.title, "description": room.description, "picture": psio::hex::to_hex_lower(&room.picture), "accent": room.accent,
        "owner": room.owner.to_string(), "private": room.private, "announce": room.announce, "slow": room.slow, "timer": room.timer,
        "keepKind": room.keep_kind, "keepN": room.keep_n, "newcomerKind": room.newcomer_kind, "newcomerN": room.newcomer_n,
        "requests": room.requests, "defaults": room.defaults, "invite": room.invite, "epoch": room.epoch, "created": room.created,
        "members": if room.private { 0 } else { room.members }, "admins": room.admins, "bans": room.bans,
        "logFirst": room.log_first, "logNext": room.log_next, "keeper": room.keeper.map(|keeper| keeper.to_string()),
    })
}

/// A room as asked, its two 64-bit numbers made numbers.
fn room_asked(chain: &Chain, name: &str) -> serde_json::Value {
    let mut room = answer(chain, None, &format!("query {{ room(name: \"{name}\") {{ {ROOM_FIELDS} }} }}"))["room"].clone();
    if !room.is_null() {
        for field in ["logFirst", "logNext"] {
            room[field] = number(&room[field]).into();
        }
    }
    room
}

fn standing(chain: &Chain, name: &str, account: AccountNumber) -> serde_json::Value {
    answer(chain, None, &format!("query {{ standing(name: \"{name}\", account: \"{account}\") {{ {STANDING_FIELDS} }} }}"))["standing"].clone()
}

/// A standing with nothing in it, and then what is given.
fn standing_of(with: serde_json::Value) -> serde_json::Value {
    let mut all = serde_json::json!({"owner": false, "rights": 0, "title": "", "member": false, "banned": false, "bannedUntil": null, "banReason": "", "mutedUntil": null, "requested": false});
    for (field, value) in with.as_object().unwrap() {
        all[field] = value.clone();
    }
    all
}

// Storage: what a transaction stored and freed, as the chain settled it
// with the transaction's sender.

/// (bytes added, bytes removed) by the transaction's own actions.
fn settled(trace: &TransactionTrace) -> (i64, i64) {
    let user = trace.storage_settled().expect("the transaction was settled").user;
    (user.objectiveAdded as i64, user.objectiveRemoved as i64)
}

/// A transaction that was accepted: what it added and removed.
macro_rules! paid {
    ($call:expr) => {{
        let result = $call;
        let stored = settled(&result.trace);
        result.get()?;
        stored
    }};
}

// ------------------------------------------------------------- createRoom

#[psibase::test_case(packages("Chat"))]
fn a_room_is_made_public_or_private_by_an_account_which_is_its_owner(chain: psibase::Chain) -> Outcome {
    let [alice, bob, _, _] = people(&chain)?;
    told(&chain);
    assert!(rooms_agree(&chain).is_empty());
    assert_eq!(told(&chain), vec![]);

    let at = now(&chain);
    by!(chain, alice).createRoom(s("lobby"), s("The Lobby"), s("Where everybody starts"), picture(7), 210, false, Some(bob)).get()?;
    let row = room(&chain, "lobby");
    let expected = Room {
        name: s("lobby"),
        title: s("The Lobby"),
        description: s("Where everybody starts"),
        picture: picture(7),
        accent: 210,
        owner: alice,
        private: false,
        announce: false,
        slow: 0,
        timer: 0,
        keep_kind: history::KEEP_ALL,
        keep_n: 0,
        newcomer_kind: history::NEWCOMER_ALL_KEPT,
        newcomer_n: 0,
        requests: false,
        defaults: permissions::TEXT | permissions::MEDIA,
        invite: chat_wire::invite::ADMINS,
        epoch: 0,
        created: at,
        members: 1,
        admins: 0,
        bans: 0,
        log_next: 1,
        log_first: 0,
        keeper: Some(bob),
        closed: false,
    };
    assert_eq!(row, expected);
    // The owner is the first member, has no admin row, and the making is the log's first entry.
    assert_eq!((member_rows(&chain, "lobby"), admin_rows(&chain, "lobby")), (vec![alice], vec![]));
    assert_eq!(logged(&chain, "lobby"), vec![(Kind::Created, alice, None, s("private=0"))]);
    assert_eq!(featured_names(&chain), vec![s("lobby")]);
    // The row to everybody, its first member to everybody, and to the owner that it is something to the room.
    assert_eq!(told(&chain), vec![changed(&row), member_event("lobby", alice, true, 1), standing_event("lobby", alice)]);
    assert_eq!(room_asked(&chain, "lobby"), room_json(&row));
    assert!(room_asked(&chain, "nosuchroom").is_null());

    // A private room: no member row, not even the owner's; no place in the featured order; its key is number 1.
    create_private(&chain, bob, "cellar")?;
    let cellar = room(&chain, "cellar");
    assert_eq!((cellar.private, cellar.members, cellar.epoch, cellar.owner), (true, 0, 1, bob));
    assert_eq!(member_rows(&chain, "cellar"), vec![]);
    assert_eq!(logged(&chain, "cellar"), vec![(Kind::Created, bob, None, s("private=1"))]);
    assert_eq!(featured_names(&chain), vec![s("lobby")]);
    // Of a private room the events say the room and the kind, and nothing else; the owner is told of itself alone.
    assert_eq!(told(&chain), vec![hint("cellar", events::index::ROOM_CHANGED), standing_event("cellar", bob)]);
    assert_eq!(room_asked(&chain, "cellar"), room_json(&cellar));
    assert_eq!(rooms_agree(&chain).len(), 2);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_room_name_is_text_of_3_to_32_small_letters_digits_and_hyphens_that_no_room_has(chain: psibase::Chain) -> Outcome {
    let [alice, bob, _, _] = people(&chain)?;
    let longest = "abcdefghijklmnopqrstuvwxyz-01234";
    for good in ["abc", "a-b", "a12", "psibase-developers", longest, "bob"] {
        create(&chain, alice, good)?;
    }
    let too_long = format!("{longest}a");
    for bad in ["", "ab", too_long.as_str(), "1ab", "-ab", "ab-", "a--b", "Abc", "a_b", "a b", "caf\u{e9}", "abc\n"] {
        no(create(&chain, alice, bad), "a room name is 3 to 32 of a-z, 0-9 and -");
        // And it is the name of no room, to every action that takes one.
        no(join(&chain, bob, bad), NO_ROOM);
        no(by!(chain, bob).sweepRoom(s(bad), 1).get(), NO_ROOM);
    }
    no(create(&chain, bob, "abc"), "room name is taken");
    no(create(&chain, alice, "abc"), "room name is taken");
    for who in [alice, CHAT] {
        no(create(&chain, who, DEFAULT), "room name is reserved");
    }
    no(join(&chain, bob, "nosuchroom"), NO_ROOM);
    assert_eq!(rooms_agree(&chain).len(), 6);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn what_a_room_says_of_itself_and_its_modes_are_held_to_their_bounds(chain: psibase::Chain) -> Outcome {
    let [alice, _, _, _] = people(&chain)?;
    create(&chain, alice, "lobby")?;
    let made = |title: &str, description: &str, picture: Vec<u8>, accent: u16| why(by!(chain, alice).createRoom(s("other"), s(title), s(description), picture, accent, false, None).get());
    let edited = |title: &str, description: &str, picture: Vec<u8>, accent: u16| why(by!(chain, alice).editRoom(s("lobby"), s(title), s(description), picture, accent).get());
    for say in [&made as &dyn Fn(&str, &str, Vec<u8>, u16) -> String, &edited] {
        assert!(say("", "", vec![], 0).contains("a title is 1 to 64 bytes"));
        assert!(say(&"t".repeat(MAX_TITLE + 1), "", vec![], 0).contains("a title is 1 to 64 bytes"));
        assert!(say("two\nlines", "", vec![], 0).contains("a title is 1 to 64 bytes"));
        assert!(say("T", &"d".repeat(MAX_DESCRIPTION + 1), vec![], 0).contains("a description is at most 160 bytes"));
        assert!(say("T", "a\ttab", vec![], 0).contains("a description is at most 160 bytes"));
        assert!(say("T", "", vec![1; 35], 0).contains("a picture is a content id"));
        assert!(say("T", "", vec![9; PICTURE_LEN], 0).contains("a picture is a content id"));
        assert!(say("T", "", vec![], HUES).contains("an accent is a hue"));
    }
    by!(chain, alice).editRoom(s("lobby"), "t".repeat(MAX_TITLE), "d".repeat(MAX_DESCRIPTION), picture(3), HUES - 1).get()?;
    let row = room(&chain, "lobby");
    assert_eq!((row.title.len(), row.description.len(), row.picture.clone(), row.accent), (MAX_TITLE, MAX_DESCRIPTION, picture(3), HUES - 1));

    // The modes.
    let modes = |announce: bool, slow: u32, defaults: u32, timer: u32, keep: (u8, u32), newcomer: (u8, u32)| why(by!(chain, alice).setModes(s("lobby"), announce, slow, defaults, timer, keep.0, keep.1, newcomer.0, newcomer.1).get());
    let (all, kept) = ((history::KEEP_ALL, 0), (history::NEWCOMER_ALL_KEPT, 0));
    assert!(modes(false, MAX_SLOW + 1, 3, 0, all, kept).contains("slow mode is at most 3600 seconds"));
    assert!(modes(false, 0, 16, 0, all, kept).contains("member permissions are the bits 1, 2 and 8"));
    assert!(modes(false, 0, 4, 0, all, kept).contains("member permissions are the bits 1, 2 and 8"), "who may invite is no member permission");
    for timer in [1, MIN_TIMER - 1, MAX_TIMER + 1] {
        assert!(modes(false, 0, 3, timer, all, kept).contains("a timer is off (0), or 5 seconds to 4 weeks"));
    }
    for keep in [(history::KEEP_ALL, 1), (history::KEEP_DAYS, 0), (history::KEEP_DAYS, MAX_KEEP_DAYS + 1), (history::KEEP_COUNT, 0), (history::KEEP_COUNT, MAX_KEEP_COUNT + 1), (3, 0)] {
        assert!(modes(false, 0, 3, 0, keep, kept).contains("history is kept whole"), "{keep:?}");
    }
    for newcomer in [(history::NEWCOMER_NOTHING, 1), (history::NEWCOMER_LAST, 0), (history::NEWCOMER_LAST, MAX_KEEP_COUNT + 1), (history::NEWCOMER_ALL_KEPT, 1), (3, 0)] {
        assert!(modes(false, 0, 3, 0, all, newcomer).contains("a newcomer is given nothing"), "{newcomer:?}");
    }
    assert_eq!(room(&chain, "lobby"), row, "a refusal changes nothing");
    told(&chain);
    assert_eq!(modes(true, MAX_SLOW, permissions::ALL, MAX_TIMER, (history::KEEP_DAYS, 30), (history::NEWCOMER_LAST, 100)), "");
    let set = room(&chain, "lobby");
    assert_eq!(set, Room { announce: true, slow: MAX_SLOW, defaults: permissions::ALL, timer: MAX_TIMER, keep_kind: history::KEEP_DAYS, keep_n: 30, newcomer_kind: history::NEWCOMER_LAST, newcomer_n: 100, log_next: row.log_next + 1, ..row });
    assert_eq!(told(&chain), vec![changed(&set)]);
    assert_eq!(room_asked(&chain, "lobby"), room_json(&set));
    assert_eq!(modes(false, 0, 0, MIN_TIMER, (history::KEEP_COUNT, 1), (history::NEWCOMER_NOTHING, 0)), "");
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Modes, alice, None, s("announce=0 slow=0 defaults=0 timer=5 keep=2:1 newcomer=0:0")));
    rooms_agree(&chain);
    Ok(())
}

// ----------------------------------------------------------------- rights

#[psibase::test_case(packages("Chat"))]
fn an_admin_without_a_right_is_refused_that_rights_actions_and_with_it_is_not(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let more = crowd(&chain, 2)?;
    let (dave, erin) = (more[0], more[1]);
    // (An invite-only room, with who may invite as a new room has it: every right has actions there.)
    create_private(&chain, alice, "lobby")?;
    let id = fake_id(9);
    let later = now(&chain) + 100_000;
    type Act<'a> = (&'static str, Box<dyn Fn(AccountNumber) -> String + 'a>);
    let name = || s("lobby");
    let acts: Vec<(u32, Vec<Act>)> = vec![
        (
            rights::INFO,
            vec![
                ("editRoom", Box::new(|who| why(by!(chain, who).editRoom(name(), s("T"), s(""), vec![], 1).get()))),
                ("setModes", Box::new(|who| why(by!(chain, who).setModes(name(), true, 5, 1, 60, 0, 0, 2, 0).get()))),
            ],
        ),
        (
            rights::INVITE,
            vec![
                ("setRequests", Box::new(|who| why(by!(chain, who).setRequests(name(), true).get()))),
                ("makeLink", Box::new(|who| why(by!(chain, who).makeLink(name(), id.clone(), s("l"), None, None).get()))),
                ("revokeLink", Box::new(|who| why(by!(chain, who).revokeLink(name(), id.clone()).get()))),
                ("approve", Box::new(|who| why(by!(chain, who).approve(name(), mallory).get()))),
                ("deny", Box::new(|who| why(by!(chain, who).deny(name(), mallory).get()))),
            ],
        ),
        (
            rights::BAN,
            vec![
                ("ban", Box::new(|who| why(by!(chain, who).ban(name(), dave, s("spam"), None).get()))),
                ("unban", Box::new(|who| why(by!(chain, who).unban(name(), dave).get()))),
                ("mute", Box::new(|who| why(by!(chain, who).mute(name(), erin, later).get()))),
                ("unmute", Box::new(|who| why(by!(chain, who).unmute(name(), erin).get()))),
            ],
        ),
        (rights::ADMINS, vec![("setAdmin", Box::new(|who| why(by!(chain, who).setAdmin(name(), carol, rights::ADMINS, s("")).get())))]),
    ];
    // Accounts that are no admin of the room: each refused, for the right it lacks.
    for (right, list) in &acts {
        for (what, act) in list {
            for who in [carol, mallory] {
                assert!(act(who).contains(&needs(*right)), "{what} by {who}");
            }
        }
    }
    let before = (room(&chain, "lobby"), member_rows(&chain, "lobby"));
    // An admin with every right but one: refused exactly that right's actions.
    for (right, _) in &acts {
        admin(&chain, alice, "lobby", bob, rights::ALL & !right)?;
        for (other, list) in &acts {
            for (what, act) in list {
                if other == right {
                    assert!(act(bob).contains(&needs(*right)), "{what} without {}", rights::word(*right));
                }
            }
        }
    }
    assert_eq!(member_rows(&chain, "lobby"), before.1);
    assert_eq!(room(&chain, "lobby").title, before.0.title);
    // The rights that are of lines, off chain (delete, pin, topics), open no action here.
    admin(&chain, alice, "lobby", bob, rights::DELETE | rights::PIN | rights::TOPICS)?;
    for (right, list) in &acts {
        for (what, act) in list {
            assert!(act(bob).contains(&needs(*right)), "{what} with delete, pin and topics only");
        }
    }
    // With exactly the one right: none of its actions is refused for want of a right, and all the others are.
    for (right, _) in &acts {
        admin(&chain, alice, "lobby", bob, *right)?;
        for (other, list) in &acts {
            for (what, act) in list {
                let said = act(bob);
                assert_eq!(said.contains("this needs the"), other != right, "{what} with {} only: {said}", rights::word(*right));
            }
        }
    }
    // What only the owner does, an admin with every right does not.
    admin(&chain, alice, "lobby", bob, rights::ALL)?;
    no(by!(chain, bob).setPrivate(name(), false).get(), OWNER_ONLY);
    no(by!(chain, bob).setInvite(name(), chat_wire::invite::MEMBERS).get(), OWNER_ONLY);
    no(by!(chain, bob).handOver(name(), bob).get(), OWNER_ONLY);
    no(by!(chain, bob).closeRoom(name()).get(), OWNER_ONLY);
    assert_eq!(room(&chain, "lobby").owner, alice);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn admins_are_named_within_the_rule(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let more = crowd(&chain, 3)?;
    let (dave, erin, frank) = (more[0], more[1], more[2]);
    create(&chain, alice, "lobby")?;
    for who in [bob, carol, dave, erin] {
        join(&chain, who, "lobby")?;
    }
    let set = |by: AccountNumber, account: AccountNumber, rights: u32| why(by!(chain, by).setAdmin(s("lobby"), account, rights, s("")).get());
    told(&chain);
    // The owner names an admin, with a title: the row, the count, the events, the log.
    let at = now(&chain);
    by!(chain, alice).setAdmin(s("lobby"), bob, rights::MODERATOR, s("Keeper of the peace")).get()?;
    let row = chain.open::<Admin, AdminTable>().get_index_pk().get(&(s("lobby"), bob)).unwrap();
    assert_eq!(row, Admin { room: s("lobby"), account: bob, rights: rights::MODERATOR, title: s("Keeper of the peace"), by: alice, at });
    assert_eq!(room(&chain, "lobby").admins, 1);
    assert_eq!(
        told(&chain),
        vec![
            (Audience::Public, Event::RoomAdmin(events::RoomAdmin { name: s("lobby"), account: bob.value, rights: rights::MODERATOR, title: s("Keeper of the peace"), admins: 1 })),
            standing_event("lobby", bob)
        ]
    );
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::AdminSet, alice, Some(bob), s("rights=14 Keeper of the peace")));

    // A MODERATOR (delete, ban, invite) names nobody, changes nobody and removes nobody.
    assert!(set(bob, carol, rights::DELETE).contains(&needs(rights::ADMINS)));
    assert!(set(bob, carol, 0).contains(&needs(rights::ADMINS)));
    assert!(set(bob, bob, rights::ALL).contains(&needs(rights::ADMINS)));

    // carol: ADMINS, BAN and INFO. She gives only rights she holds.
    assert_eq!(set(alice, carol, rights::ADMINS | rights::BAN | rights::INFO), "");
    for lacking in [rights::DELETE, rights::INVITE, rights::PIN, rights::TOPICS, rights::BAN | rights::DELETE, rights::ALL] {
        assert!(set(carol, dave, lacking).contains("an admin gives only rights it holds itself"), "{lacking}");
    }
    assert_eq!(set(carol, dave, rights::BAN | rights::INFO), "");
    assert_eq!(set(carol, dave, rights::BAN), "", "and changes an admin all of whose rights she holds");
    assert_eq!(set(carol, erin, rights::ADMINS | rights::BAN | rights::INFO), "", "as strong as herself, never stronger");
    // She touches no admin who holds a right she lacks: bob holds delete and invite.
    for rights in [0, rights::BAN, rights::INFO] {
        assert!(set(carol, bob, rights).contains("that admin holds a right you do not"), "{rights}");
    }
    assert_eq!(admin_rows(&chain, "lobby").iter().find(|(account, _)| *account == bob).unwrap().1, rights::MODERATOR);
    // Nobody changes its own row, up or down; the owner has no row to change, by anybody.
    for rights in [rights::ALL, rights::BAN, 0] {
        assert!(set(carol, carol, rights).contains("nobody changes its own rights: resign gives them up"));
    }
    assert!(set(alice, alice, rights::ALL).contains("the owner holds every right and has no admin row"));
    assert!(set(carol, alice, rights::BAN).contains("the owner holds every right and has no admin row"));
    assert!(set(carol, alice, 0).contains("the owner holds every right and has no admin row"));
    // An equal removes an equal (erin holds what carol holds), and the removed is an admin no longer.
    assert_eq!(set(erin, carol, 0), "");
    assert!(set(carol, dave, rights::BAN).contains(&needs(rights::ADMINS)));
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::AdminRemoved, erin, Some(carol), s("")));
    assert!(set(erin, carol, 0).contains("not an admin"));

    // Who can be an admin, and the form of what is given.
    assert!(set(alice, frank, rights::BAN).contains("an admin of a public room is a member of it"));
    assert!(set(alice, mallory, rights::BAN).contains("an admin of a public room is a member of it"));
    assert!(set(alice, account!("nobody"), rights::BAN).contains(NO_ACCOUNT));
    assert!(set(alice, carol, 128).contains("rights are the bits 1 to 64"));
    assert!(set(alice, carol, rights::ALL + 1).contains("rights are the bits 1 to 64"));
    no(by!(chain, alice).setAdmin(s("lobby"), carol, rights::BAN, "t".repeat(MAX_ADMIN_TITLE + 1)).get(), "an admin's title is at most 32 bytes");
    no(by!(chain, alice).setAdmin(s("lobby"), carol, rights::BAN, s("two\nlines")).get(), "an admin's title is at most 32 bytes");
    by!(chain, alice).ban(s("lobby"), carol, s(""), None).get()?;
    assert!(set(alice, carol, rights::BAN).contains("a banned account is not made an admin"));
    assert_eq!(admin_rows(&chain, "lobby"), vec![(bob, rights::MODERATOR), (dave, rights::BAN), (erin, rights::ADMINS | rights::BAN | rights::INFO)]);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_room_has_at_most_64_admins_and_a_private_rooms_need_be_no_members(chain: psibase::Chain) -> Outcome {
    let [alice, _, _, _] = people(&chain)?;
    let all = crowd(&chain, MAX_ADMINS as usize + 1)?;
    create_private(&chain, alice, "cellar")?;
    for account in &all[..MAX_ADMINS as usize] {
        admin(&chain, alice, "cellar", *account, rights::MODERATOR)?;
    }
    assert_eq!(room(&chain, "cellar").admins, MAX_ADMINS);
    no(admin(&chain, alice, "cellar", all[MAX_ADMINS as usize], rights::BAN), "a room has at most 64 admins");
    // Changing one of the 64 is not one more.
    admin(&chain, alice, "cellar", all[0], rights::BAN)?;
    admin(&chain, alice, "cellar", all[1], 0)?;
    admin(&chain, alice, "cellar", all[MAX_ADMINS as usize], rights::BAN)?;
    assert_eq!((room(&chain, "cellar").admins, member_rows(&chain, "cellar")), (MAX_ADMINS, vec![]));
    let asked = list(&chain, None, "roomAdmins", "name: \"cellar\"", "room account rights title by at", 50);
    assert_eq!(asked.len(), MAX_ADMINS as usize);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn an_admin_resigns_its_own_row_and_one_who_leaves_a_public_room_is_an_admin_no_longer(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    create(&chain, alice, "lobby")?;
    join(&chain, bob, "lobby")?;
    join(&chain, carol, "lobby")?;
    admin(&chain, alice, "lobby", bob, rights::MODERATOR)?;
    admin(&chain, alice, "lobby", carol, rights::ALL)?;
    // Only an admin has a row to give up: not a member, not the owner.
    no(by!(chain, alice).resign(s("lobby")).get(), "not an admin");
    told(&chain);
    by!(chain, bob).resign(s("lobby")).get()?;
    assert_eq!((admin_rows(&chain, "lobby"), room(&chain, "lobby").admins), (vec![(carol, rights::ALL)], 1));
    assert_eq!(member_rows(&chain, "lobby"), vec![alice, bob, carol], "it stays a member");
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Resigned, bob, Some(bob), s("")));
    assert_eq!(told(&chain), vec![(Audience::Public, Event::RoomAdmin(events::RoomAdmin { name: s("lobby"), account: bob.value, rights: 0, title: s(""), admins: 1 })), standing_event("lobby", bob)]);
    no(by!(chain, bob).resign(s("lobby")).get(), "not an admin");
    no(by!(chain, bob).ban(s("lobby"), carol, s(""), None).get(), &needs(rights::BAN));
    // An admin of a public room who leaves gives its row up with its membership, and that is in the log.
    let entries = logged(&chain, "lobby").len();
    by!(chain, carol).leaveRoom(s("lobby")).get()?;
    assert_eq!((admin_rows(&chain, "lobby"), member_rows(&chain, "lobby")), (vec![], vec![alice, bob]));
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Resigned, carol, Some(carol), s("")));
    // A member who leaves is not in the log.
    by!(chain, bob).leaveRoom(s("lobby")).get()?;
    assert_eq!(logged(&chain, "lobby").len(), entries + 1);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn only_the_owner_hands_a_room_over_and_is_then_a_plain_member(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    create(&chain, alice, "lobby")?;
    join(&chain, bob, "lobby")?;
    admin(&chain, alice, "lobby", bob, rights::ALL)?;
    let hand = |by: AccountNumber, to: AccountNumber| why(by!(chain, by).handOver(s("lobby"), to).get());
    assert!(hand(bob, bob).contains(OWNER_ONLY));
    assert!(hand(carol, carol).contains(OWNER_ONLY));
    assert!(hand(alice, alice).contains("already the owner"));
    assert!(hand(alice, account!("nobody")).contains(NO_ACCOUNT));
    assert!(hand(alice, carol).contains("the new owner must be a member of the room"));
    join(&chain, carol, "lobby")?;
    by!(chain, alice).ban(s("lobby"), carol, s(""), Some(now(&chain) + 50)).get()?;
    assert!(hand(alice, carol).contains("the new owner is banned"));
    told(&chain);

    // To bob, who was an admin: his row goes (the owner has none), and alice is a member like any other.
    assert_eq!(hand(alice, bob), "");
    let row = room(&chain, "lobby");
    assert_eq!((row.owner, row.admins, admin_rows(&chain, "lobby")), (bob, 0, vec![]));
    assert_eq!(member_rows(&chain, "lobby"), vec![alice, bob]);
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::HandedOver, alice, Some(bob), s("")));
    assert_eq!(told(&chain), vec![changed(&row), standing_event("lobby", alice), standing_event("lobby", bob)]);
    assert_eq!(standing(&chain, "lobby", alice), standing_of(serde_json::json!({"member": true})));
    assert_eq!(standing(&chain, "lobby", bob), standing_of(serde_json::json!({"owner": true, "rights": rights::ALL, "member": true})));
    // The old owner does nothing an owner or an admin does; the new one does all of it.
    assert!(hand(alice, alice).contains(OWNER_ONLY));
    no(by!(chain, alice).closeRoom(s("lobby")).get(), OWNER_ONLY);
    no(by!(chain, alice).editRoom(s("lobby"), s("T"), s(""), vec![], 0).get(), &needs(rights::INFO));
    no(by!(chain, alice).setAdmin(s("lobby"), alice, rights::ALL, s("")).get(), &needs(rights::ADMINS));
    by!(chain, bob).editRoom(s("lobby"), s("Bob's"), s(""), vec![], 0).get()?;
    // The new owner cannot leave; the old one can, and can be banned.
    no(by!(chain, bob).leaveRoom(s("lobby")).get(), "the owner cannot leave");
    by!(chain, bob).ban(s("lobby"), alice, s("was the owner"), None).get()?;
    assert_eq!(member_rows(&chain, "lobby"), vec![bob]);

    // A private room: the new owner need be no member (there are none), and must be an account.
    create_private(&chain, bob, "cellar")?;
    no(by!(chain, bob).handOver(s("cellar"), account!("nobody")).get(), NO_ACCOUNT);
    by!(chain, bob).handOver(s("cellar"), carol).get()?;
    assert_eq!((room(&chain, "cellar").owner, member_rows(&chain, "cellar")), (carol, vec![]));
    assert_eq!(standing(&chain, "cellar", bob), standing_of(serde_json::json!({})));
    rooms_agree(&chain);
    Ok(())
}

// ----------------------------------------------------------- bans and mutes

#[psibase::test_case(packages("Chat"))]
fn the_owner_is_never_banned_or_muted_and_an_admin_only_by_one_who_could_remove_it(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    let more = crowd(&chain, 2)?;
    let (dave, erin) = (more[0], more[1]);
    create(&chain, alice, "lobby")?;
    for who in [bob, carol, dave, erin] {
        join(&chain, who, "lobby")?;
    }
    // bob: a moderator with the admins right. carol: ban, info (a right bob lacks). dave: ban only. erin: a moderator.
    admin(&chain, alice, "lobby", bob, rights::MODERATOR | rights::ADMINS)?;
    admin(&chain, alice, "lobby", carol, rights::BAN | rights::INFO)?;
    admin(&chain, alice, "lobby", dave, rights::BAN)?;
    admin(&chain, alice, "lobby", erin, rights::MODERATOR)?;
    let later = now(&chain) + 1000;
    let ban = |by: AccountNumber, account: AccountNumber| why(by!(chain, by).ban(s("lobby"), account, s("r"), None).get());
    let mute = |by: AccountNumber, account: AccountNumber| why(by!(chain, by).mute(s("lobby"), account, later).get());
    // The owner: by nobody.
    for who in [bob, carol, dave, erin] {
        assert!(ban(who, alice).contains("the owner cannot be banned"), "{who}");
        assert!(mute(who, alice).contains("the owner cannot be muted"), "{who}");
    }
    // Oneself: not even the owner.
    for who in [alice, bob, erin] {
        assert!(ban(who, who).contains("not yourself") && mute(who, who).contains("not yourself"), "{who}");
    }
    // An admin: a moderator has the ban right and not the right to remove an admin, so not another admin, weaker or not.
    for target in [bob, carol, dave] {
        assert!(ban(erin, target).contains("an admin is banned only by one who could remove that admin"), "{target}");
        assert!(mute(erin, target).contains("an admin is muted only by one who could remove that admin"), "{target}");
    }
    // bob could remove dave and erin (he holds all they hold) and not carol (she holds info).
    assert!(ban(bob, carol).contains("an admin is banned only by one who could remove that admin"));
    assert!(mute(bob, carol).contains("an admin is muted only by one who could remove that admin"));
    assert!(ban(dave, erin).contains("an admin is banned only by one who could remove that admin"));
    assert_eq!((ban_rows(&chain, "lobby"), mute_rows(&chain, "lobby")), (vec![], vec![]));
    // A mute leaves an admin what it is; a ban takes its row, its membership, and tells of each.
    assert_eq!(mute(bob, dave), "");
    assert!(admin_rows(&chain, "lobby").contains(&(dave, rights::BAN)));
    told(&chain);
    assert_eq!(ban(bob, dave), "");
    assert!(!admin_rows(&chain, "lobby").iter().any(|(account, _)| *account == dave));
    assert_eq!(member_rows(&chain, "lobby"), vec![alice, bob, carol, erin]);
    assert_eq!(
        told(&chain),
        vec![
            (Audience::Public, Event::RoomAdmin(events::RoomAdmin { name: s("lobby"), account: dave.value, rights: 0, title: s(""), admins: 3 })),
            (Audience::Public, Event::RoomBan(events::RoomBan { name: s("lobby"), account: dave.value, banned: true, until: 0, members: 4, bans: 1 })),
            standing_event("lobby", dave)
        ]
    );
    assert_eq!(ban(bob, erin), "");
    // The owner bans any admin.
    assert_eq!(ban(alice, carol), "");
    assert_eq!(mute(alice, bob), "");
    assert_eq!(admin_rows(&chain, "lobby"), vec![(bob, rights::MODERATOR | rights::ADMINS)]);
    assert_eq!(banned_accounts(&chain, "lobby"), vec![carol, dave, erin]);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_ban_takes_the_member_row_and_a_waiting_request_and_keeps_the_account_out(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    create(&chain, alice, "lobby")?;
    join(&chain, bob, "lobby")?;
    // (A request waits only in an invite-only room.)
    create_private(&chain, alice, "cellar")?;
    by!(chain, alice).setRequests(s("cellar"), true).get()?;
    join(&chain, carol, "cellar")?;
    assert_eq!((member_rows(&chain, "lobby"), request_rows(&chain, "cellar").len()), (vec![alice, bob], 1));
    // The form of a ban.
    no(by!(chain, alice).ban(s("lobby"), bob, "r".repeat(MAX_REASON + 1), None).get(), "a reason is at most 160 bytes");
    no(by!(chain, alice).ban(s("lobby"), bob, s("two\nlines"), None).get(), "a reason is at most 160 bytes");
    for past in [0, 1, now(&chain)] {
        no(by!(chain, alice).ban(s("lobby"), bob, s(""), Some(past)).get(), "a ban ends after now, or never");
        no(by!(chain, alice).mute(s("lobby"), bob, past).get(), "a mute ends after now");
    }
    told(&chain);
    let at = now(&chain);
    by!(chain, alice).ban(s("lobby"), bob, s("spam"), None).get()?;
    assert_eq!(ban_rows(&chain, "lobby"), vec![Ban { room: s("lobby"), account: bob, by: alice, reason: s("spam"), until: None, at }]);
    assert_eq!(member_rows(&chain, "lobby"), vec![alice]);
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Banned, alice, Some(bob), s("until=0 epoch=0 spam")));
    assert_eq!(told(&chain), vec![(Audience::Public, Event::RoomBan(events::RoomBan { name: s("lobby"), account: bob.value, banned: true, until: 0, members: 1, bans: 1 })), standing_event("lobby", bob)]);
    // carol's request goes with her ban, and that is told (of an invite-only room: as hints).
    by!(chain, alice).ban(s("cellar"), carol, s(""), None).get()?;
    assert_eq!(request_rows(&chain, "cellar"), vec![]);
    assert_eq!(told(&chain), vec![hint("cellar", events::index::ROOM_REQUEST), hint("cellar", events::index::ROOM_BAN), standing_event("cellar", carol)]);
    // One who is nothing to the room is banned like anybody.
    by!(chain, alice).ban(s("lobby"), carol, "r".repeat(MAX_REASON), Some(at + 500)).get()?;
    assert_eq!(
        told(&chain),
        vec![(Audience::Public, Event::RoomBan(events::RoomBan { name: s("lobby"), account: carol.value, banned: true, until: at + 500, members: 1, bans: 2 })), standing_event("lobby", carol)]
    );
    assert_eq!(logged(&chain, "lobby").last().unwrap().3, format!("until={} epoch=0 {}", at + 500, "r".repeat(MAX_REASON)), "the longest reason fits a detail whole");
    // Banned: no joining. The ban is what keeps an account out of a public room, and nothing else does.
    for who in [bob, carol] {
        no(join(&chain, who, "lobby"), "banned");
    }
    no(join(&chain, carol, "cellar"), "banned");
    // Anybody can be banned, whatever it is to the room or to Chat.
    by!(chain, alice).ban(s("lobby"), mallory, s(""), None).get()?;
    by!(chain, alice).ban(s("lobby"), account!("nobody"), s(""), None).get()?;
    assert_eq!(room(&chain, "lobby").bans, 4);
    // A ban of an account banned already replaces the ban: one row, the new words.
    by!(chain, alice).ban(s("lobby"), bob, s("again"), Some(at + 900)).get()?;
    let row = ban_rows(&chain, "lobby").into_iter().find(|row| row.account == bob).unwrap();
    assert_eq!((row.reason.as_str(), row.until, room(&chain, "lobby").bans), ("again", Some(at + 900), 4));
    // Lifted: by the ban right; then it joins, by itself.
    no(by!(chain, bob).unban(s("lobby"), bob).get(), &needs(rights::BAN));
    by!(chain, alice).unban(s("lobby"), bob).get()?;
    no(by!(chain, alice).unban(s("lobby"), bob).get(), "not banned");
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Unbanned, alice, Some(bob), s("")));
    join(&chain, bob, "lobby")?;
    assert_eq!((member_rows(&chain, "lobby"), request_rows(&chain, "lobby").len()), (vec![alice, bob], 0));
    // Mutes: the row, replaced by another mute, lifted.
    by!(chain, alice).mute(s("lobby"), bob, at + 100).get()?;
    by!(chain, alice).mute(s("lobby"), bob, at + 200).get()?;
    let mutes = mute_rows(&chain, "lobby");
    assert_eq!((mutes.len(), mutes[0].account, mutes[0].by, mutes[0].until), (1, bob, alice, at + 200));
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Muted, alice, Some(bob), format!("until={}", at + 200)));
    by!(chain, alice).unmute(s("lobby"), bob).get()?;
    no(by!(chain, alice).unmute(s("lobby"), bob).get(), "not muted");
    assert_eq!((mute_rows(&chain, "lobby"), logged(&chain, "lobby").last().unwrap().0), (vec![], Kind::Unmuted));
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_ban_and_a_mute_that_have_ended_bind_nobody_and_anybody_sweeps_them(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let dave = crowd(&chain, 1)?[0];
    create(&chain, alice, "lobby")?;
    join(&chain, bob, "lobby")?;
    let at = now(&chain);
    by!(chain, alice).ban(s("lobby"), bob, s("for an hour"), Some(at + 3600)).get()?;
    by!(chain, alice).ban(s("lobby"), carol, s("for two"), Some(at + 7200)).get()?;
    by!(chain, alice).ban(s("lobby"), dave, s("for good"), None).get()?;
    by!(chain, alice).mute(s("lobby"), mallory, at + 3600).get()?;
    by!(chain, alice).mute(s("lobby"), account!("nobody"), at + 7200).get()?;
    assert_eq!(standing(&chain, "lobby", bob), standing_of(serde_json::json!({"banned": true, "bannedUntil": at + 3600, "banReason": "for an hour"})));
    assert_eq!(standing(&chain, "lobby", dave), standing_of(serde_json::json!({"banned": true, "banReason": "for good"})));
    assert_eq!(standing(&chain, "lobby", mallory), standing_of(serde_json::json!({"mutedUntil": at + 3600})));
    no(join(&chain, bob, "lobby"), "banned");
    // Nothing has ended: nothing is swept.
    by!(chain, mallory).sweepRoom(s("lobby"), 64).get()?;
    assert_eq!((ban_rows(&chain, "lobby").len(), mute_rows(&chain, "lobby").len()), (3, 2));

    // An hour on. The rows are there, and bind nobody: bob is not banned to anybody who asks, and joins.
    pass(&chain, 3600);
    assert_eq!((ban_rows(&chain, "lobby").len(), room(&chain, "lobby").bans), (3, 3));
    assert_eq!(standing(&chain, "lobby", bob), standing_of(serde_json::json!({})));
    assert_eq!(standing(&chain, "lobby", mallory), standing_of(serde_json::json!({})));
    assert_eq!(standing(&chain, "lobby", carol)["banned"], true);
    join(&chain, bob, "lobby")?;
    assert_eq!(member_rows(&chain, "lobby"), vec![alice, bob]);
    assert_eq!(standing(&chain, "lobby", bob), standing_of(serde_json::json!({"member": true})));
    no(join(&chain, carol, "lobby"), "banned");
    // And can be made an admin, while his ended ban's row still lies there.
    admin(&chain, alice, "lobby", bob, rights::BAN)?;
    // The lists give every row, with its end.
    assert_eq!(texts(&list(&chain, None, "roomBans", "name: \"lobby\"", "account until", 50), "account"), names_of(&[bob, carol, dave]));

    // Anybody sweeps what has ended (an account that cannot chat, here), one row at a time or more: and nothing else.
    by!(chain, mallory).sweepRoom(s("lobby"), 1).get()?;
    assert_eq!((banned_accounts(&chain, "lobby"), room(&chain, "lobby").bans, mute_rows(&chain, "lobby").len()), (vec![carol, dave], 2, 2));
    by!(chain, mallory).sweepRoom(s("lobby"), 64).get()?;
    assert_eq!(mute_rows(&chain, "lobby").iter().map(|row| row.account).collect::<Vec<_>>(), vec![account!("nobody")]);
    assert_eq!(banned_accounts(&chain, "lobby"), vec![carol, dave]);
    // A sweep is not in the admin log.
    assert!(logged(&chain, "lobby").iter().all(|entry| entry.0 != Kind::Unbanned && entry.0 != Kind::Unmuted));
    // An ended ban can be lifted too (its row goes to whoever lifts it), and a ban with no end never ends.
    pass(&chain, 3600);
    by!(chain, bob).unban(s("lobby"), carol).get()?;
    by!(chain, bob).unmute(s("lobby"), account!("nobody")).get()?;
    pass(&chain, 400 * DAY);
    by!(chain, carol).sweepRoom(s("lobby"), 64).get()?;
    assert_eq!(banned_accounts(&chain, "lobby"), vec![dave]);
    no(join(&chain, dave, "lobby"), "banned");
    no(by!(chain, mallory).sweepRoom(s("lobby"), 0).get(), "1 to 64 rows are swept at a time");
    no(by!(chain, mallory).sweepRoom(s("lobby"), 65).get(), "1 to 64 rows are swept at a time");
    rooms_agree(&chain);
    Ok(())
}

// ------------------------------------------------------------------ links

/// How long an action ran, by the trace, in nanoseconds; and what it returned.
fn ran(trace: &TransactionTrace, service: AccountNumber, method: &str) -> Option<(i64, Vec<u8>)> {
    fn within(action: &ActionTrace, service: AccountNumber, method: MethodNumber) -> Option<(i64, Vec<u8>)> {
        if action.action.service == service && action.action.method == method {
            return Some((action.total_time.ticks(), action.raw_retval.clone()));
        }
        action.inner_traces.iter().find_map(|inner| match &inner.inner {
            InnerTraceEnum::ActionTrace(inner) => within(inner, service, method),
            _ => None,
        })
    }
    trace.action_traces.iter().find_map(|action| within(action, service, MethodNumber::from(method)))
}

#[psibase::test_case(packages("Chat"))]
fn a_link_lets_in_whoever_its_key_signed_for_and_nobody_else(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let more = crowd(&chain, 3)?;
    let (dave, erin, frank) = (more[0], more[1], more[2]);
    // (Links are an invite-only room's. A public room has none: anybody joins it.)
    create_private(&chain, alice, "lobby")?;
    create(&chain, alice, "open")?;
    no(by!(chain, alice).makeLink(s("open"), fake_id(1), s(""), None, None).get(), "a public room is joined by anybody: it has no invite links and no requests");
    no(by!(chain, bob).joinByLink(s("open"), fake_id(1), vec![1; 64]).get(), "a public room is joined by anybody: joinRoom");
    let (key, id) = link_key(7);
    let (other_key, other_id) = link_key(8);
    let at = now(&chain);

    // The form of a link.
    let make = |id: Vec<u8>, label: &str, expires: Option<u32>, limit: Option<u32>| why(by!(chain, alice).makeLink(s("lobby"), id, s(label), expires, limit).get());
    let mut odd = id.clone();
    odd[0] = 4;
    for bad in [vec![], id[..32].to_vec(), [id.clone(), vec![0]].concat(), odd] {
        assert!(make(bad, "", None, None).contains("a link's id is a compressed secp256k1 public key"));
    }
    assert!(make(id.clone(), &"l".repeat(MAX_LABEL + 1), None, None).contains("a link's label is at most 32 bytes"));
    assert!(make(id.clone(), "", None, Some(0)).contains("a link lets in at least 1"));
    assert!(make(id.clone(), "", Some(at), None).contains("a link expires after now, or never"));
    no(by!(chain, bob).makeLink(s("lobby"), id.clone(), s(""), None, None).get(), &needs(rights::INVITE));
    told(&chain);
    let made_at = now(&chain);
    assert_eq!(make(id.clone(), "for friends", Some(at + 1000), Some(3)), "");
    assert_eq!(link_rows(&chain, "lobby"), vec![Link { room: s("lobby"), id: id.clone(), by: alice, label: s("for friends"), expires: Some(at + 1000), limit: Some(3), used: 0, revoked: false, at: made_at }]);
    assert_eq!(told(&chain), vec![hint("lobby", events::index::ROOM_LINK)]);
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::LinkMade, alice, None, format!("id={} expires={} limit=3 for friends", psio::hex::to_hex_lower(&id), at + 1000)));
    assert!(make(id.clone(), "", None, None).contains("the room has this link already"));
    assert_eq!(make(other_id.clone(), "", None, None), "");

    let come = |who: AccountNumber, id: &[u8], sig: Vec<u8>| why(by!(chain, who).joinByLink(s("lobby"), id.to_vec(), sig).get());
    // A signature of the wrong length is no signature; a link that is not the room's is no link.
    assert!(come(bob, &id, vec![1; 63]).contains("a link's signature is 64 bytes"));
    assert!(come(bob, &id, vec![1; 65]).contains("a link's signature is 64 bytes"));
    assert!(come(bob, &fake_id(5), vec![1; 64]).contains("no such link"));
    // THE WRONG SIGNATURE: by another key; of nothing; the right key's for this account in another room.
    assert!(come(bob, &id, signed(&other_key, "lobby", bob)).contains("signature invalid"));
    assert!(come(bob, &id, vec![1; 64]).contains("signature invalid"));
    assert!(come(bob, &id, vec![0; 64]).contains("signature invalid"));
    assert!(come(bob, &id, signed(&key, "lobbz", bob)).contains("signature invalid"));
    // A SIGNATURE MADE FOR ANOTHER ACCOUNT: carol's, shown by bob (who saw it go by).
    let carols = signed(&key, "lobby", carol);
    assert!(come(bob, &id, carols.clone()).contains("signature invalid"));
    // The high-s twin of a good signature is not accepted either: one signature, one encoding.
    let good = signed(&key, "lobby", bob);
    let twin = {
        let signature = k256::ecdsa::Signature::from_slice(&good).unwrap();
        let (r, s) = (signature.r(), signature.s());
        k256::ecdsa::Signature::from_scalars(*r, -*s).unwrap().to_bytes().to_vec()
    };
    assert!(twin != good && come(bob, &id, twin).contains("signature invalid"));
    assert_eq!((link_row(&chain, "lobby", &id).used, request_rows(&chain, "lobby")), (0, vec![]), "nothing was counted and nobody waits");
    told(&chain);

    // A GOOD ONE: bob's request waits, marked with the link, the link has been used once, and none of it is in the admin log.
    let entries = logged(&chain, "lobby").len();
    let came_at = now(&chain);
    let joined = by!(chain, bob).joinByLink(s("lobby"), id.clone(), good.clone());
    // The transaction's CPU time as the chain billed it: what `cpu-limit` answered `transact` at its end.
    let billed = |trace: &TransactionTrace| ran(trace, account!("cpu-limit"), "getCpuTime").and_then(|(_, answer)| Some(i64::from_le_bytes(answer.get(..8)?.try_into().ok()?)));
    let (join_ns, verify_ns) = (ran(&joined.trace, CHAT, "joinByLink").unwrap().0, ran(&joined.trace, account!("verify-k1"), "verifySys").unwrap().0);
    let cpu = billed(&joined.trace);
    joined.get()?;
    assert_eq!((link_row(&chain, "lobby", &id).used, request_rows(&chain, "lobby")), (1, vec![Request { room: s("lobby"), account: bob, link: id.clone(), at: came_at }]));
    assert_eq!(member_rows(&chain, "lobby"), vec![], "no member row, ever");
    assert_eq!(logged(&chain, "lobby").len(), entries);
    assert_eq!(told(&chain), vec![hint("lobby", events::index::ROOM_LINK), hint("lobby", events::index::ROOM_REQUEST), standing_event("lobby", bob)]);
    // What it costs, beside a plain join of a public room (psitest's clock, this machine; the whole action, the check inside it).
    let plain = by!(chain, dave).joinRoom(s("open"));
    let plain_ns = ran(&plain.trace, CHAT, "joinRoom").unwrap().0;
    let plain_cpu = billed(&plain.trace);
    plain.get()?;
    println!("LINK-JOIN-COST joinByLink={join_ns}ns of which verify-k1::verifySys={verify_ns}ns, transaction billed {cpu:?}ns; joinRoom={plain_ns}ns, transaction billed {plain_cpu:?}ns");
    assert!(verify_ns > 0 && join_ns > verify_ns);
    // The same signature again: he waits already, and is not counted twice.
    assert!(come(bob, &id, good).contains("already asked"));
    assert_eq!(come(carol, &id, carols), "");
    // USED UP: the third comes, the fourth does not.
    assert_eq!(come(erin, &id, signed(&key, "lobby", erin)), "");
    assert_eq!(link_row(&chain, "lobby", &id).used, 3);
    assert!(come(frank, &id, signed(&key, "lobby", frank)).contains("this link has been used up"));
    // REVOKED.
    no(by!(chain, bob).revokeLink(s("lobby"), other_id.clone()).get(), &needs(rights::INVITE));
    no(by!(chain, alice).revokeLink(s("lobby"), fake_id(5)).get(), "no such link");
    by!(chain, alice).revokeLink(s("lobby"), other_id.clone()).get()?;
    no(by!(chain, alice).revokeLink(s("lobby"), other_id.clone()).get(), "this link is revoked already");
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::LinkRevoked, alice, None, format!("id={}", psio::hex::to_hex_lower(&other_id))));
    assert!(come(frank, &other_id, signed(&other_key, "lobby", frank)).contains("this link was revoked"));
    // EXPIRED: a link good for an hour, an hour on.
    let (hour_key, hour_id) = link_key(9);
    assert_eq!(make(hour_id.clone(), "", Some(now(&chain) + 3600), None), "");
    pass(&chain, 3600);
    assert!(come(frank, &hour_id, signed(&hour_key, "lobby", frank)).contains("this link has expired"));
    // A banned account comes by no link.
    let (open_key, open_id) = link_key(10);
    assert_eq!(make(open_id.clone(), "", None, None), "");
    by!(chain, alice).ban(s("lobby"), frank, s(""), None).get()?;
    assert!(come(frank, &open_id, signed(&open_key, "lobby", frank)).contains("banned"));
    assert_eq!(request_rows(&chain, "lobby").iter().map(|row| row.account).collect::<Vec<_>>(), vec![bob, carol, erin]);

    // The links that are over go by a sweep once they were made more than a day ago; the open one stays.
    by!(chain, mallory).sweepRoom(s("lobby"), 64).get()?;
    assert_eq!(link_rows(&chain, "lobby").len(), 4, "not yet a day old");
    pass(&chain, DAY);
    by!(chain, mallory).sweepRoom(s("lobby"), 64).get()?;
    assert_eq!(link_rows(&chain, "lobby").iter().map(|link| link.id.clone()).collect::<Vec<_>>(), vec![open_id]);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_room_has_at_most_32_links_in_use(chain: psibase::Chain) -> Outcome {
    let [alice, _, _, mallory] = people(&chain)?;
    create_private(&chain, alice, "lobby")?;
    let make = |n: u8| why(by!(chain, alice).makeLink(s("lobby"), fake_id(n), s(""), None, None).get());
    for n in 0..MAX_LINKS as u8 {
        assert_eq!(make(n), "");
    }
    assert!(make(100).contains("a room has at most 32 links in use"));
    // A revoked link is not in use; its row stays until it is swept, and the rows too are bounded.
    for n in 0..MAX_LINKS as u8 {
        by!(chain, alice).revokeLink(s("lobby"), fake_id(n)).get()?;
        assert_eq!(make(100 + n), "");
    }
    assert_eq!(link_rows(&chain, "lobby").len(), MAX_LINK_ROWS);
    by!(chain, alice).revokeLink(s("lobby"), fake_id(100)).get()?;
    assert!(make(200).contains("the room keeps too many links that are over: sweepRoom first"));
    pass(&chain, DAY);
    by!(chain, mallory).sweepRoom(s("lobby"), 64).get()?;
    assert_eq!(link_rows(&chain, "lobby").len(), MAX_LINKS - 1);
    assert_eq!(make(200), "");
    // The list of them, a page at a time, in the order of their ids.
    let asked = list(&chain, None, "roomLinks", "name: \"lobby\"", "room id by label expires limit used revoked at", 7);
    assert_eq!(texts(&asked, "id"), link_rows(&chain, "lobby").iter().map(|link| psio::hex::to_hex_lower(&link.id)).collect::<Vec<_>>());
    assert_eq!(asked.len(), MAX_LINKS);
    rooms_agree(&chain);
    Ok(())
}

// --------------------------------------------------------------- requests

#[psibase::test_case(packages("Chat"))]
fn an_invite_only_room_with_requests_on_takes_a_request_that_waits_for_who_invites(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let more = crowd(&chain, 2)?;
    let (dave, erin) = (more[0], more[1]);
    // A PUBLIC room takes no requests: anybody joins it.
    create(&chain, alice, "open")?;
    no(by!(chain, alice).setRequests(s("open"), true).get(), "a public room is joined by anybody: it has no invite links and no requests");
    for (what, said) in [("approve", why(by!(chain, alice).approve(s("open"), bob).get())), ("deny", why(by!(chain, alice).deny(s("open"), bob).get())), ("admit", why(by!(chain, alice).admit(s("open"), bob).get()))] {
        assert!(said.contains("a public room is joined by anybody"), "{what}: {said}");
    }
    create_private(&chain, alice, "lobby")?;
    no(join(&chain, bob, "lobby"), "an invite-only room is joined by an invitation");
    no(by!(chain, alice).setRequests(s("lobby"), false).get(), "requests are off already");
    by!(chain, alice).setRequests(s("lobby"), true).get()?;
    no(by!(chain, alice).setRequests(s("lobby"), true).get(), "requests are on already");
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Requests, alice, None, s("on=1")));
    told(&chain);
    // A join makes a request, and no member; asked once.
    let at = now(&chain);
    join(&chain, bob, "lobby")?;
    assert_eq!(request_rows(&chain, "lobby"), vec![Request { room: s("lobby"), account: bob, link: vec![], at }]);
    assert_eq!(member_rows(&chain, "lobby"), vec![]);
    assert_eq!(told(&chain), vec![hint("lobby", events::index::ROOM_REQUEST), standing_event("lobby", bob)]);
    assert_eq!(standing(&chain, "lobby", bob), standing_of(serde_json::json!({"requested": true})));
    no(join(&chain, bob, "lobby"), "already asked");
    for who in [carol, dave, erin] {
        join(&chain, who, "lobby")?;
    }
    assert_eq!(list(&chain, None, "roomRequests", "name: \"lobby\"", "account", 50).len(), 4);
    // Approving and denying are for who invites: here the owner and the admins with the invite right.
    no(by!(chain, bob).approve(s("lobby"), bob).get(), &needs(rights::INVITE));
    no(by!(chain, carol).deny(s("lobby"), bob).get(), &needs(rights::INVITE));
    // APPROVE: the request gone, and nothing else written (the key travels sealed, off chain).
    by!(chain, alice).approve(s("lobby"), bob).get()?;
    assert_eq!((member_rows(&chain, "lobby"), request_rows(&chain, "lobby").len(), room(&chain, "lobby").members), (vec![], 3, 0));
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Approved, alice, Some(bob), s("")));
    assert_eq!(told(&chain).into_iter().rev().take(2).rev().collect::<Vec<_>>(), vec![hint("lobby", events::index::ROOM_REQUEST), standing_event("lobby", bob)]);
    no(by!(chain, alice).approve(s("lobby"), bob).get(), "no request of that account waits");
    // DENY: the request goes; it may ask again.
    by!(chain, alice).deny(s("lobby"), carol).get()?;
    assert_eq!((member_rows(&chain, "lobby"), request_rows(&chain, "lobby").len()), (vec![], 2));
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Denied, alice, Some(carol), s("")));
    no(by!(chain, alice).deny(s("lobby"), carol).get(), "no request of that account waits");
    join(&chain, carol, "lobby")?;
    // A request is withdrawn by leaving; that is in no log.
    let entries = logged(&chain, "lobby").len();
    by!(chain, carol).leaveRoom(s("lobby")).get()?;
    no(by!(chain, carol).leaveRoom(s("lobby")).get(), "not a member, and no request waits");
    assert_eq!((request_rows(&chain, "lobby").len(), logged(&chain, "lobby").len()), (2, entries));
    // A request that did not come by a link is not for `admit`.
    no(by!(chain, alice).admit(s("lobby"), dave).get(), "this request did not come by a link: approve or deny it");
    // An admin with the invite right approves; requests off again: who waits goes on waiting, and nobody else asks.
    by!(chain, alice).setAdmin(s("lobby"), bob, rights::INVITE, s("")).get()?;
    by!(chain, bob).setRequests(s("lobby"), false).get()?;
    assert_eq!(request_rows(&chain, "lobby").iter().map(|row| row.account).collect::<Vec<_>>(), vec![dave, erin]);
    by!(chain, bob).approve(s("lobby"), dave).get()?;
    no(join(&chain, mallory, "lobby"), "an invite-only room is joined by an invitation");
    by!(chain, bob).deny(s("lobby"), erin).get()?;
    assert_eq!((member_rows(&chain, "lobby"), request_rows(&chain, "lobby")), (vec![], vec![]));
    let asked = list(&chain, None, "roomRequests", "name: \"lobby\"", "account", 50);
    assert_eq!(asked.len(), 0);
    rooms_agree(&chain);
    Ok(())
}

// ----------------------------------------------------------- private rooms

#[psibase::test_case(packages("Chat"))]
fn a_private_room_has_no_member_rows_ever_and_is_joined_by_a_link_whose_request_is_admitted(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let more = crowd(&chain, 3)?;
    let (dave, erin, frank) = (more[0], more[1], more[2]);
    create_private(&chain, alice, "cellar")?;
    assert_eq!(room(&chain, "cellar").epoch, 1);
    // Requests off: only an invitation.
    no(join(&chain, bob, "cellar"), "an invite-only room is joined by an invitation");
    let (key, id) = link_key(21);
    by!(chain, alice).makeLink(s("cellar"), id.clone(), s("the door"), None, None).get()?;
    told(&chain);
    let at = now(&chain);
    by!(chain, bob).joinByLink(s("cellar"), id.clone(), signed(&key, "cellar", bob)).get()?;
    // A request marked with the link; no member row; the link counted.
    assert_eq!(request_rows(&chain, "cellar"), vec![Request { room: s("cellar"), account: bob, link: id.clone(), at }]);
    assert_eq!((member_rows(&chain, "cellar"), room(&chain, "cellar").members, link_row(&chain, "cellar", &id).used), (vec![], 0, 1));
    // Told as hints: the room and the kind, never who; and to bob alone that something of his changed.
    assert_eq!(told(&chain), vec![hint("cellar", events::index::ROOM_LINK), hint("cellar", events::index::ROOM_REQUEST), standing_event("cellar", bob)]);
    assert_eq!(standing(&chain, "cellar", bob), standing_of(serde_json::json!({"requested": true})));
    no(by!(chain, bob).joinByLink(s("cellar"), id.clone(), signed(&key, "cellar", bob)).get(), "already asked");
    assert_eq!(link_row(&chain, "cellar", &id).used, 1);
    for who in [carol, dave, erin] {
        by!(chain, who).joinByLink(s("cellar"), id.clone(), signed(&key, "cellar", who)).get()?;
    }
    told(&chain);

    // ADMIT, once the key has been sent: by who invites (in a new room the owner and the admins with the invite
    // right). The request goes, and nothing else is written. Not one who came by the link (the chain knows no
    // members here), not a stranger.
    no(by!(chain, bob).admit(s("cellar"), bob).get(), &needs(rights::INVITE));
    no(by!(chain, mallory).admit(s("cellar"), bob).get(), &needs(rights::INVITE));
    by!(chain, alice).admit(s("cellar"), bob).get()?;
    assert_eq!((request_rows(&chain, "cellar").len(), member_rows(&chain, "cellar"), room(&chain, "cellar").members), (3, vec![], 0));
    assert_eq!(logged(&chain, "cellar").last().unwrap(), &(Kind::Admitted, alice, Some(bob), s("")));
    assert_eq!(told(&chain), vec![hint("cellar", events::index::ROOM_REQUEST), standing_event("cellar", bob)]);
    assert_eq!(standing(&chain, "cellar", bob), standing_of(serde_json::json!({})), "the chain does not say who is in a private room");
    no(by!(chain, alice).admit(s("cellar"), bob).get(), "no request of that account waits");
    // An admin without the invite right does not admit; an admin with it does.
    no(by!(chain, bob).admit(s("cellar"), carol).get(), &needs(rights::INVITE));
    no(by!(chain, mallory).admit(s("cellar"), carol).get(), &needs(rights::INVITE));
    admin(&chain, alice, "cellar", mallory, rights::BAN | rights::DELETE)?;
    no(by!(chain, mallory).admit(s("cellar"), carol).get(), &needs(rights::INVITE));
    admin(&chain, alice, "cellar", mallory, rights::INVITE)?;
    by!(chain, mallory).admit(s("cellar"), carol).get()?;
    assert_eq!(logged(&chain, "cellar").last().unwrap(), &(Kind::Admitted, mallory, Some(carol), s("")));
    admin(&chain, alice, "cellar", mallory, 0)?;
    no(by!(chain, mallory).admit(s("cellar"), dave).get(), &needs(rights::INVITE));
    // The invite right admits whatever became of the link.
    by!(chain, alice).revokeLink(s("cellar"), id.clone()).get()?;
    by!(chain, alice).admit(s("cellar"), dave).get()?;
    assert_eq!(request_rows(&chain, "cellar").iter().map(|row| row.account).collect::<Vec<_>>(), vec![erin]);

    // With requests on, a private room takes a plain request; approving it writes no member.
    by!(chain, alice).setRequests(s("cellar"), true).get()?;
    join(&chain, frank, "cellar")?;
    by!(chain, alice).approve(s("cellar"), frank).get()?;
    by!(chain, alice).approve(s("cellar"), erin).get()?;
    assert_eq!((request_rows(&chain, "cellar"), member_rows(&chain, "cellar"), room(&chain, "cellar").members), (vec![], vec![], 0));
    assert_eq!(featured_names(&chain), Vec::<String>::new());

    // A BAN BUMPS THE EPOCH: every device stops sending under the old key. A mute does not, nor does an unban.
    told(&chain);
    by!(chain, alice).ban(s("cellar"), bob, s("leaked"), None).get()?;
    assert_eq!(room(&chain, "cellar").epoch, 2);
    assert_eq!(logged(&chain, "cellar").last().unwrap(), &(Kind::Banned, alice, Some(bob), s("until=0 epoch=2 leaked")));
    assert_eq!(told(&chain), vec![hint("cellar", events::index::ROOM_BAN), standing_event("cellar", bob)]);
    by!(chain, alice).ban(s("cellar"), carol, s(""), Some(now(&chain) + 60)).get()?;
    assert_eq!(room(&chain, "cellar").epoch, 3);
    by!(chain, alice).mute(s("cellar"), dave, now(&chain) + 60).get()?;
    by!(chain, alice).unban(s("cellar"), bob).get()?;
    assert_eq!(room(&chain, "cellar").epoch, 3);
    // In a public room a ban changes no epoch.
    create(&chain, alice, "lobby")?;
    by!(chain, alice).ban(s("lobby"), bob, s(""), None).get()?;
    assert_eq!(room(&chain, "lobby").epoch, 0);
    // Every event of the private room was a hint or somebody's own standing.
    by!(chain, alice).setAdmin(s("cellar"), dave, rights::MODERATOR, s("m")).get()?;
    by!(chain, alice).editRoom(s("cellar"), s("Cellar"), s(""), vec![], 0).get()?;
    by!(chain, dave).resign(s("cellar")).get()?;
    for (audience, event) in told(&chain) {
        match event {
            Event::RoomHint(hint) => assert_eq!((audience, hint.name.as_str()), (Audience::Public, "cellar")),
            Event::RoomStanding(own) => assert_eq!(audience, Audience::Accounts(vec![own.account])),
            Event::RoomChanged(row) if row.name == "lobby" => {}
            Event::RoomMember(row) if row.name == "lobby" => {}
            Event::RoomBan(row) if row.name == "lobby" => {}
            other => panic!("a private room told {other:?}"),
        }
    }
    // To the queries: its row is there, its member list is empty, and it is in no list of rooms.
    assert_eq!(room_asked(&chain, "cellar"), room_json(&room(&chain, "cellar")));
    assert_eq!(list(&chain, None, "roomMembers", "name: \"cellar\"", "account", 50).len(), 0);
    assert_eq!(texts(&list(&chain, None, "rooms", "", "name", 50), "name"), vec![DEFAULT, "lobby"]);
    assert_eq!(texts(&list(&chain, None, "searchRooms", "prefix: \"c\"", "name", 50), "name"), Vec::<String>::new());
    rooms_agree(&chain);
    Ok(())
}

/// WHO MAY INVITE: the owner's choice, one of three, and what the chain holds each account to under each.
#[psibase::test_case(packages("Chat"))]
fn the_owner_says_who_invites_into_an_invite_only_room_and_no_stranger_does_under_any_choice(chain: psibase::Chain) -> Outcome {
    use chat_wire::invite;
    const OWNER_INVITES: &str = "in this room only the owner invites";
    let [alice, bob, carol, mallory] = people(&chain)?;
    let more = crowd(&chain, 4)?;
    let (dave, erin, frank, gina) = (more[0], more[1], more[2], more[3]);
    create_private(&chain, alice, "attic")?;
    // bob holds every right, carol is a moderator (the invite right among hers), dave bans and nothing else;
    // mallory is nothing to the room.
    admin(&chain, alice, "attic", bob, rights::ALL)?;
    admin(&chain, alice, "attic", carol, rights::MODERATOR)?;
    admin(&chain, alice, "attic", dave, rights::BAN)?;
    // A new room's: the owner and those given the invite right. To the queries too.
    assert_eq!(room(&chain, "attic").invite, invite::ADMINS);
    assert_eq!(room_asked(&chain, "attic")["invite"], 1);

    // THE OWNER SETS IT, and nobody else: not an admin with every right.
    no(by!(chain, bob).setInvite(s("attic"), invite::OWNER).get(), OWNER_ONLY);
    no(by!(chain, mallory).setInvite(s("attic"), invite::MEMBERS).get(), OWNER_ONLY);
    no(by!(chain, alice).setInvite(s("attic"), 3).get(), "who may invite is 0 (any member), 1 (the owner and admins with the invite right) or 2 (the owner only)");
    no(by!(chain, alice).setInvite(s("attic"), invite::ADMINS).get(), "that is who may invite already");
    no(by!(chain, alice).setInvite(s("nosuchroom"), invite::OWNER).get(), NO_ROOM);
    // A public room has nobody who invites: anybody joins.
    create(&chain, alice, "open")?;
    no(by!(chain, alice).setInvite(s("open"), invite::OWNER).get(), "a public room is joined by anybody: nobody invites");
    assert_eq!(room(&chain, "attic").invite, invite::ADMINS);

    // Every action of an invitation, by `who`: what each said. (A link of its own number made and revoked,
    // requests on and off, and a request of nobody approved, denied and admitted: where the account may
    // invite, the first four are done and the last three find no request.)
    let n = std::cell::Cell::new(100u8);
    let acts = |who: AccountNumber| -> Vec<(&'static str, String)> {
        n.set(n.get() + 1);
        let id = fake_id(n.get());
        vec![
            ("makeLink", why(by!(chain, who).makeLink(s("attic"), id.clone(), s(""), None, None).get())),
            ("revokeLink", why(by!(chain, who).revokeLink(s("attic"), id).get())),
            ("setRequests on", why(by!(chain, who).setRequests(s("attic"), true).get())),
            ("setRequests off", why(by!(chain, who).setRequests(s("attic"), false).get())),
            ("approve", why(by!(chain, who).approve(s("attic"), account!("nobody")).get())),
            ("deny", why(by!(chain, who).deny(s("attic"), account!("nobody")).get())),
            ("admit", why(by!(chain, who).admit(s("attic"), account!("nobody")).get())),
        ]
    };
    let invites = |who: AccountNumber| {
        let said = acts(who);
        assert!(said[..4].iter().all(|(_, said)| said.is_empty()) && said[4..].iter().all(|(_, said)| said.contains("no request of that account waits")), "{who} invites: {said:?}");
    };
    let refused = |who: AccountNumber, words: &str| {
        let before = (link_rows(&chain, "attic"), request_rows(&chain, "attic"), room(&chain, "attic"));
        for (what, said) in acts(who) {
            assert!(said.contains(words), "{what} by {who}: {said:?}");
        }
        assert_eq!((link_rows(&chain, "attic"), request_rows(&chain, "attic"), room(&chain, "attic")), before, "{who} changed nothing");
    };

    // THE OWNER AND THOSE GIVEN THE INVITE RIGHT (1).
    for who in [alice, bob, carol] {
        invites(who);
    }
    refused(dave, &needs(rights::INVITE));
    refused(mallory, &needs(rights::INVITE));

    // THE OWNER ONLY (2): no admin, whatever its rights.
    told(&chain);
    by!(chain, alice).setInvite(s("attic"), invite::OWNER).get()?;
    assert_eq!((room(&chain, "attic").invite, room_asked(&chain, "attic")["invite"].clone()), (invite::OWNER, 2.into()));
    assert_eq!(logged(&chain, "attic").last().unwrap(), &(Kind::Invite, alice, None, s("who=2")));
    assert_eq!(told(&chain), vec![hint("attic", events::index::ROOM_CHANGED)]);
    invites(alice);
    for who in [bob, carol, dave, mallory] {
        refused(who, OWNER_INVITES);
    }

    // ANY MEMBER (0). The chain keeps no member list of this room, so it holds every account to what (1) does:
    // the owner and the admins with the invite right make links and answer requests, and A STRANGER DOES
    // NOTHING: it makes no link, lets nobody in, and removes nobody's request. (What the choice changes is off
    // chain: the members' devices accept the room's key passed on by a plain member.)
    by!(chain, alice).setInvite(s("attic"), invite::MEMBERS).get()?;
    assert_eq!(logged(&chain, "attic").last().unwrap(), &(Kind::Invite, alice, None, s("who=0")));
    for who in [alice, bob, carol] {
        invites(who);
    }
    refused(dave, &needs(rights::INVITE));
    refused(mallory, &needs(rights::INVITE));
    // With real requests waiting: one that came by a link, one that asked.
    let (key, id) = link_key(51);
    by!(chain, carol).makeLink(s("attic"), id.clone(), s(""), None, None).get()?;
    by!(chain, erin).joinByLink(s("attic"), id.clone(), signed(&key, "attic", erin)).get()?;
    by!(chain, alice).setRequests(s("attic"), true).get()?;
    join(&chain, frank, "attic")?;
    // One who came in by the link and was admitted is, to the chain, a stranger still.
    by!(chain, gina).joinByLink(s("attic"), id.clone(), signed(&key, "attic", gina)).get()?;
    by!(chain, carol).admit(s("attic"), gina).get()?;
    let waiting = request_rows(&chain, "attic");
    assert_eq!(waiting.iter().map(|row| row.account).collect::<Vec<_>>(), vec![erin, frank]);
    for who in [mallory, gina, dave, erin] {
        for said in [
            why(by!(chain, who).admit(s("attic"), erin).get()),
            why(by!(chain, who).deny(s("attic"), erin).get()),
            why(by!(chain, who).approve(s("attic"), frank).get()),
            why(by!(chain, who).deny(s("attic"), frank).get()),
            why(by!(chain, who).revokeLink(s("attic"), id.clone()).get()),
            why(by!(chain, who).makeLink(s("attic"), fake_id(99), s(""), None, None).get()),
        ] {
            assert!(said.contains(&needs(rights::INVITE)), "{who}: {said:?}");
        }
    }
    assert_eq!((request_rows(&chain, "attic"), member_rows(&chain, "attic"), link_row(&chain, "attic", &id).revoked), (waiting, vec![], false), "no stranger added anybody or destroyed a request");
    // A banned account does not come by the link, under any choice.
    by!(chain, dave).ban(s("attic"), mallory, s(""), None).get()?;
    no(by!(chain, mallory).joinByLink(s("attic"), id.clone(), signed(&key, "attic", mallory)).get(), "banned");
    // Who invites answers them.
    by!(chain, carol).admit(s("attic"), erin).get()?;
    by!(chain, bob).approve(s("attic"), frank).get()?;
    assert_eq!(request_rows(&chain, "attic"), vec![]);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn the_owner_makes_a_room_invite_only_and_public_again(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    create(&chain, alice, "lobby")?;
    join(&chain, bob, "lobby")?;
    join(&chain, carol, "lobby")?;
    admin(&chain, alice, "lobby", bob, rights::ALL)?;
    no(by!(chain, bob).setPrivate(s("lobby"), true).get(), OWNER_ONLY);
    no(by!(chain, alice).setPrivate(s("lobby"), false).get(), "the room is public already");
    told(&chain);
    // PUBLIC TO PRIVATE: no place in the featured order, the key's number up by one, the list no longer kept.
    by!(chain, alice).setPrivate(s("lobby"), true).get()?;
    let row = room(&chain, "lobby");
    assert_eq!((row.private, row.epoch, featured_names(&chain)), (true, 1, vec![]));
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Private, alice, None, s("private=1 epoch=1")));
    assert_eq!(told(&chain), vec![hint("lobby", events::index::ROOM_CHANGED)]);
    no(by!(chain, alice).setPrivate(s("lobby"), true).get(), "the room is invite-only already");
    // The old rows lie there until they are swept, and are a membership to no query.
    assert_eq!(member_rows(&chain, "lobby"), vec![alice, bob, carol]);
    assert_eq!(room_asked(&chain, "lobby")["members"], 0);
    assert_eq!(list(&chain, None, "roomMembers", "name: \"lobby\"", "account", 50).len(), 0);
    assert_eq!(standing(&chain, "lobby", carol), standing_of(serde_json::json!({})));
    assert_eq!(list(&chain, Some(carol), "myRooms", "user: \"carol\"", "room { name }", 50).len(), 0);
    // No member row is written from here on.
    by!(chain, alice).setRequests(s("lobby"), true).get()?;
    let more = crowd(&chain, 3)?;
    let (dave, erin, frank) = (more[0], more[1], more[2]);
    join(&chain, dave, "lobby")?;
    by!(chain, alice).approve(s("lobby"), dave).get()?;
    assert_eq!(member_rows(&chain, "lobby"), vec![alice, bob, carol]);
    // A link, one who came by it, and one who asked: all waiting when the room goes public.
    let (key, id) = link_key(61);
    by!(chain, alice).makeLink(s("lobby"), id.clone(), s(""), None, None).get()?;
    by!(chain, erin).joinByLink(s("lobby"), id.clone(), signed(&key, "lobby", erin)).get()?;
    join(&chain, frank, "lobby")?;
    assert_eq!(standing(&chain, "lobby", frank), standing_of(serde_json::json!({"requested": true})));
    // INVITE-ONLY TO PUBLIC: not while rows of the public time are left; anybody sweeps them.
    no(by!(chain, alice).setPrivate(s("lobby"), false).get(), "the old member list is still being cleared: sweepRoom first");
    by!(chain, mallory).sweepRoom(s("lobby"), 2).get()?;
    assert_eq!((member_rows(&chain, "lobby"), room(&chain, "lobby").members), (vec![carol], 1));
    no(by!(chain, alice).setPrivate(s("lobby"), false).get(), "the old member list is still being cleared");
    by!(chain, mallory).sweepRoom(s("lobby"), 64).get()?;
    assert_eq!((member_rows(&chain, "lobby"), room(&chain, "lobby").members), (vec![], 0));
    told(&chain);
    by!(chain, alice).setPrivate(s("lobby"), false).get()?;
    // It starts with the owner alone, in the featured order again, the key's number as it was, and takes no requests.
    let row = room(&chain, "lobby");
    assert_eq!((row.private, row.requests, row.epoch, row.members, member_rows(&chain, "lobby"), featured_names(&chain)), (false, false, 1, 1, vec![alice], vec![s("lobby")]));
    assert_eq!(logged(&chain, "lobby").last().unwrap(), &(Kind::Private, alice, None, s("private=0 epoch=1")));
    assert_eq!(told(&chain), vec![changed(&row), member_event("lobby", alice, true, 1)]);
    // THE LINK AND THE REQUESTS OF THE INVITE-ONLY TIME ARE NOTHING TO A PUBLIC ROOM. The rows lie there; no
    // query shows them, nobody comes by the link, and nobody answers a request or makes a link.
    assert_eq!((link_rows(&chain, "lobby").len(), request_rows(&chain, "lobby").iter().map(|row| row.account).collect::<Vec<_>>()), (1, vec![erin, frank]));
    assert_eq!(standing(&chain, "lobby", frank), standing_of(serde_json::json!({})));
    for field in ["roomLinks", "roomRequests"] {
        assert_eq!(list_page(&chain, None, field, "name: \"lobby\"", "room").0.len(), 0, "{field}");
    }
    assert_eq!(list(&chain, Some(frank), "myRooms", &format!("user: \"{frank}\""), "room {{ name }}".replace("{{", "{").replace("}}", "}").as_str(), 50).len(), 0);
    no(by!(chain, mallory).joinByLink(s("lobby"), id.clone(), signed(&key, "lobby", mallory)).get(), "a public room is joined by anybody: joinRoom");
    for said in [
        why(by!(chain, alice).approve(s("lobby"), frank).get()),
        why(by!(chain, alice).admit(s("lobby"), erin).get()),
        why(by!(chain, alice).deny(s("lobby"), erin).get()),
        why(by!(chain, alice).revokeLink(s("lobby"), id.clone()).get()),
        why(by!(chain, alice).makeLink(s("lobby"), fake_id(3), s(""), None, None).get()),
        why(by!(chain, alice).setRequests(s("lobby"), true).get()),
    ] {
        assert!(said.contains("a public room is joined by anybody: it has no invite links and no requests"), "{said:?}");
    }
    // One who asked joins by itself, like anybody (a stranger too): a member at once, and its request goes with that.
    told(&chain);
    join(&chain, frank, "lobby")?;
    join(&chain, mallory, "lobby")?;
    let mut in_it = vec![alice, mallory, frank];
    in_it.sort_by_key(|account| account.value);
    assert_eq!((member_rows(&chain, "lobby"), request_rows(&chain, "lobby").iter().map(|row| row.account).collect::<Vec<_>>()), (in_it, vec![erin]));
    assert_eq!(
        told(&chain),
        vec![
            (Audience::Public, Event::RoomRequest(events::RoomRequest { name: s("lobby"), account: frank.value, waiting: false })),
            member_event("lobby", frank, true, 2),
            standing_event("lobby", frank),
            member_event("lobby", mallory, true, 3),
            standing_event("lobby", mallory),
        ]
    );
    // bob, an admin through the invite-only time, is one still; and joins like anybody.
    assert_eq!(admin_rows(&chain, "lobby"), vec![(bob, rights::ALL)]);
    join(&chain, bob, "lobby")?;
    // INVITE-ONLY AGAIN: not while a link or a request of the earlier time is left (no old link opens the room
    // again); anybody sweeps them, all of them, whatever their age.
    no(by!(chain, alice).setPrivate(s("lobby"), true).get(), "links or requests of an earlier invite-only time are still being cleared: sweepRoom first");
    by!(chain, mallory).sweepRoom(s("lobby"), 1).get()?;
    assert_eq!((link_rows(&chain, "lobby").len(), request_rows(&chain, "lobby").len()), (0, 1));
    no(by!(chain, alice).setPrivate(s("lobby"), true).get(), "links or requests of an earlier invite-only time are still being cleared");
    told(&chain);
    by!(chain, mallory).sweepRoom(s("lobby"), 64).get()?;
    assert_eq!((link_rows(&chain, "lobby").len(), request_rows(&chain, "lobby").len()), (0, 0));
    assert_eq!(
        told(&chain),
        vec![changed(&room(&chain, "lobby")), (Audience::Public, Event::RoomRequest(events::RoomRequest { name: s("lobby"), account: erin.value, waiting: false })), standing_event("lobby", erin)]
    );
    rooms_agree(&chain);
    // The number goes up again, and who may invite is what it was.
    by!(chain, alice).setPrivate(s("lobby"), true).get()?;
    assert_eq!((room(&chain, "lobby").epoch, room(&chain, "lobby").invite), (2, chat_wire::invite::ADMINS));
    Ok(())
}

// ---------------------------------------------------------------- the log

#[psibase::test_case(packages("Chat"))]
fn every_governing_action_is_one_entry_of_the_admin_log_and_nothing_else_is(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let dave = crowd(&chain, 1)?[0];
    let (key, id) = link_key(31);
    let hex = psio::hex::to_hex_lower(&id);
    let start = now(&chain);
    create(&chain, alice, "lobby")?;
    let mut expected = vec![(Kind::Created, alice, None, s("private=0"))];
    macro_rules! entry {
        ($call:expr, $($entry:expr)?) => {{
            $call.get()?;
            $(expected.push($entry);)?
            assert_eq!(logged(&chain, "lobby"), expected);
        }};
    }
    // Not logged: a join, a link join, a leaving, a sweep.
    entry!(by!(chain, bob).joinRoom(s("lobby")),);
    entry!(by!(chain, carol).joinRoom(s("lobby")),);
    entry!(by!(chain, alice).editRoom(s("lobby"), s("The Lobby"), s("d"), vec![], 3), (Kind::Edited, alice, None, s("The Lobby")));
    entry!(by!(chain, alice).setModes(s("lobby"), true, 30, 11, 3600, 1, 7, 1, 50), (Kind::Modes, alice, None, s("announce=1 slow=30 defaults=11 timer=3600 keep=1:7 newcomer=1:50")));
    entry!(by!(chain, alice).setAdmin(s("lobby"), bob, rights::ALL, s("Second")), (Kind::AdminSet, alice, Some(bob), s("rights=127 Second")));
    entry!(by!(chain, bob).setAdmin(s("lobby"), carol, rights::MODERATOR, s("")), (Kind::AdminSet, bob, Some(carol), s("rights=14 ")));
    entry!(by!(chain, bob).setAdmin(s("lobby"), carol, 0, s("")), (Kind::AdminRemoved, bob, Some(carol), s("")));
    entry!(by!(chain, bob).ban(s("lobby"), carol, s("spam"), Some(start + 9000)), (Kind::Banned, bob, Some(carol), format!("until={} epoch=0 spam", start + 9000)));
    entry!(by!(chain, bob).unban(s("lobby"), carol), (Kind::Unbanned, bob, Some(carol), s("")));
    entry!(by!(chain, bob).mute(s("lobby"), dave, start + 9000), (Kind::Muted, bob, Some(dave), format!("until={}", start + 9000)));
    entry!(by!(chain, bob).unmute(s("lobby"), dave), (Kind::Unmuted, bob, Some(dave), s("")));
    entry!(by!(chain, dave).joinRoom(s("lobby")),);
    entry!(by!(chain, dave).leaveRoom(s("lobby")),);
    entry!(by!(chain, mallory).sweepRoom(s("lobby"), 64),);
    entry!(by!(chain, bob).resign(s("lobby")), (Kind::Resigned, bob, Some(bob), s("")));
    entry!(by!(chain, alice).handOver(s("lobby"), bob), (Kind::HandedOver, alice, Some(bob), s("")));
    entry!(by!(chain, bob).setPrivate(s("lobby"), true), (Kind::Private, bob, None, s("private=1 epoch=1")));
    // (Invite-only: who invites, links, requests.)
    entry!(by!(chain, bob).setInvite(s("lobby"), chat_wire::invite::OWNER), (Kind::Invite, bob, None, s("who=2")));
    entry!(by!(chain, bob).makeLink(s("lobby"), id.clone(), s("door"), None, Some(5)), (Kind::LinkMade, bob, None, format!("id={hex} expires=0 limit=5 door")));
    entry!(by!(chain, carol).joinByLink(s("lobby"), id.clone(), signed(&key, "lobby", carol)),);
    entry!(by!(chain, bob).revokeLink(s("lobby"), id.clone()), (Kind::LinkRevoked, bob, None, format!("id={hex}")));
    entry!(by!(chain, bob).setRequests(s("lobby"), true), (Kind::Requests, bob, None, s("on=1")));
    entry!(by!(chain, dave).joinRoom(s("lobby")),);
    entry!(by!(chain, bob).deny(s("lobby"), dave), (Kind::Denied, bob, Some(dave), s("")));
    entry!(by!(chain, dave).joinRoom(s("lobby")),);
    entry!(by!(chain, bob).approve(s("lobby"), dave), (Kind::Approved, bob, Some(dave), s("")));
    entry!(by!(chain, bob).setRequests(s("lobby"), false), (Kind::Requests, bob, None, s("on=0")));
    // (A link join, admitted.)
    let (key2, id2) = link_key(32);
    let hex2 = psio::hex::to_hex_lower(&id2);
    entry!(by!(chain, bob).makeLink(s("lobby"), id2.clone(), s(""), None, None), (Kind::LinkMade, bob, None, format!("id={hex2} expires=0 limit=0 ")));
    entry!(by!(chain, dave).joinByLink(s("lobby"), id2.clone(), signed(&key2, "lobby", dave)),);
    entry!(by!(chain, bob).admit(s("lobby"), dave), (Kind::Admitted, bob, Some(dave), s("")));
    // A refused action writes nothing.
    no(by!(chain, alice).closeRoom(s("lobby")).get(), OWNER_ONLY);
    assert_eq!(logged(&chain, "lobby"), expected);

    // Each entry has its place and the time of its block; the room says which it keeps.
    let rows = log_rows(&chain, "lobby");
    assert!(rows.iter().enumerate().all(|(at, row)| row.seq == at as u64 && row.at >= start && row.room == "lobby"));
    let row = room(&chain, "lobby");
    assert_eq!((row.log_first, row.log_next), (0, expected.len() as u64));

    // THE QUERY: newest first, a page at a time, each page asked with the last `seq` of the one before.
    let mut asked = Vec::new();
    let mut before = String::new();
    loop {
        let (page, info) = list_page(&chain, None, "roomLog", &format!("name: \"lobby\", first: 7{before}"), "room seq at actor kind subject detail");
        assert!(page.len() <= 7 && !page.is_empty());
        before = format!(", before: {}", number(&page.last().unwrap()["seq"]));
        asked.extend(page);
        if info["hasNextPage"] != true {
            break;
        }
    }
    let read: Vec<_> = asked
        .iter()
        .map(|node| (Kind::of(node["kind"].as_u64().unwrap() as u8).unwrap(), node["actor"].as_str().unwrap().to_string(), node["subject"].as_str().map(|text| text.to_string()), node["detail"].as_str().unwrap().to_string(), number(&node["seq"])))
        .collect();
    let stored: Vec<_> = expected.iter().enumerate().rev().map(|(seq, (kind, actor, subject, detail))| (*kind, actor.to_string(), subject.map(|subject| subject.to_string()), detail.clone(), seq as u64)).collect();
    assert_eq!(read, stored);
    assert_eq!(asked[0]["at"].as_u64().unwrap() as u32, rows.last().unwrap().at);
    // From a place in it, and of no room.
    let (page, info) = list_page(&chain, None, "roomLog", "name: \"lobby\", before: 2", "seq");
    assert_eq!((page.iter().map(|node| number(&node["seq"])).collect::<Vec<_>>(), info["hasNextPage"].clone()), (vec![1, 0], false.into()));
    assert_eq!(list_page(&chain, None, "roomLog", "name: \"nosuchroom\"", "seq").0.len(), 0);

    // The closing is its last entry.
    entry!(by!(chain, bob).closeRoom(s("lobby")), (Kind::Closed, bob, None, s("")));
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_room_keeps_the_last_1024_entries_and_whoever_writes_one_more_removes_the_oldest(chain: psibase::Chain) -> Outcome {
    let [alice, bob, _, _] = people(&chain)?;
    // (An invite-only room: requests, turned on and off, are its.)
    create_private(&chain, alice, "lobby")?;
    admin(&chain, alice, "lobby", bob, rights::INVITE)?;
    // Entries 0 (made) and 1 (bob named); alice fills the log to its bound, 1,024, with entries of one size.
    let mut on = false;
    let mut toggle = |who: AccountNumber| {
        on = !on;
        by!(chain, who).setRequests(s("lobby"), on)
    };
    let mut filling = (0, 0);
    while room(&chain, "lobby").log_next < MAX_LOG {
        filling = paid!(toggle(alice));
    }
    let row = room(&chain, "lobby");
    assert_eq!((row.log_first, row.log_next, log_rows(&chain, "lobby").len() as u64), (0, MAX_LOG, MAX_LOG));
    assert_eq!(logged(&chain, "lobby")[0].0, Kind::Created);
    // While it fills, each entry is paid by its writer and nothing is freed.
    let entry = filling.0;
    assert!(entry > 0 && filling.1 == 0, "{filling:?}");

    // One more, by bob: the oldest (alice's, the making) goes, and bob's transaction is credited what it held.
    let oldest = log_rows(&chain, "lobby")[0].clone();
    let (added, removed) = paid!(toggle(bob));
    let row = room(&chain, "lobby");
    let rows = log_rows(&chain, "lobby");
    assert_eq!((row.log_first, row.log_next, rows.len() as u64), (1, MAX_LOG + 1, MAX_LOG));
    assert_eq!((rows[0].seq, rows.last().unwrap().seq, rows.last().unwrap().actor), (1, MAX_LOG, bob));
    assert!(!rows.contains(&oldest));
    assert_eq!(added, entry, "bob paid for his entry");
    assert!(removed > 0, "and was credited the entry he removed, which alice had paid for");
    println!("LOG-TRIM entry written +{added}, oldest removed -{removed} (the oldest: {} bytes of detail; a filling entry: 4)", oldest.detail.len());
    // And so on: always the last 1,024, each writer credited the entry it pushes out (here one of the same size: net nothing).
    for n in 0..5u64 {
        let (added, removed) = paid!(toggle(alice));
        let row = room(&chain, "lobby");
        assert_eq!((row.log_first, row.log_next, log_rows(&chain, "lobby").len() as u64), (2 + n, MAX_LOG + 2 + n, MAX_LOG));
        if n > 0 {
            assert_eq!((added, removed), (entry, entry), "an entry of one size for an entry of the same size");
        }
    }
    // The query ends where the room's log begins.
    let first = room(&chain, "lobby").log_first;
    let (page, info) = list_page(&chain, None, "roomLog", &format!("name: \"lobby\", before: {}, first: 50", first + 3), "seq");
    assert_eq!((page.iter().map(|node| number(&node["seq"])).collect::<Vec<_>>(), info["hasNextPage"].clone()), (vec![first + 2, first + 1, first], false.into()));
    let (page, info) = list_page(&chain, None, "roomLog", "name: \"lobby\", first: 50", "seq");
    assert_eq!((page.len(), number(&page[0]["seq"]), info["hasNextPage"].clone()), (50, room(&chain, "lobby").log_next - 1, true.into()));
    rooms_agree(&chain);
    Ok(())
}

// ------------------------------------------------- the network's own room

#[psibase::test_case(packages("Chat"))]
fn the_networks_own_room_is_there_from_the_install_with_no_title_owned_by_the_service_account(chain: psibase::Chain) -> Outcome {
    assert_eq!(DEFAULT, "everyone");
    let install = told(&chain);
    let row = room(&chain, DEFAULT);
    // The one thing the install told: the whole row, to everybody.
    assert_eq!(install, vec![changed(&row)]);
    // EMPTY title and picture (a view shows the network's name and logo), public, owned by `chat`, nobody's member row.
    assert_eq!((row.title.as_str(), row.picture.len(), row.description.as_str()), ("", 0, ""));
    assert_eq!((row.owner, row.private, row.members, row.admins, row.closed, row.epoch), (CHAT, false, 0, 0, false, 0));
    assert!(row.created > 0 && row.created <= now(&chain));
    assert_eq!(logged(&chain, DEFAULT), vec![(Kind::Created, CHAT, None, s("private=0"))]);
    assert_eq!(chain.open::<Room, RoomTable>().get_index_pk().iter().count(), 1, "and no other room");
    assert_eq!((member_rows(&chain, DEFAULT), featured_names(&chain)), (vec![], vec![]));
    assert_eq!(room_asked(&chain, DEFAULT), room_json(&row));

    // `init` is the service account's alone, and with the room there it does nothing and tells nothing.
    let [alice, bob, _, mallory] = people(&chain)?;
    told(&chain);
    for other in [alice, mallory, account!("root")] {
        no(by!(chain, other).init().get(), "the chat account only");
    }
    pass(&chain, 500);
    by!(chain, CHAT).init().get()?;
    assert_eq!(room(&chain, DEFAULT), row);
    // Nor does it put back what was changed since.
    admin(&chain, CHAT, DEFAULT, alice, rights::ALL)?;
    by!(chain, alice).editRoom(s(DEFAULT), s(""), s("Said by an admin"), vec![], 7).get()?;
    by!(chain, alice).ban(s(DEFAULT), bob, s(""), None).get()?;
    let changed_row = room(&chain, DEFAULT);
    told(&chain);
    by!(chain, CHAT).init().get()?;
    assert_eq!((room(&chain, DEFAULT), banned_accounts(&chain, DEFAULT)), (changed_row, vec![bob]));
    assert_eq!(told(&chain), vec![]);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn the_networks_own_room_is_never_closed_made_private_handed_over_joined_or_left(chain: psibase::Chain) -> Outcome {
    let [alice, bob, _, mallory] = people(&chain)?;
    let own = || s(DEFAULT);
    admin(&chain, CHAT, DEFAULT, alice, rights::ALL)?;
    let before = room(&chain, DEFAULT);
    told(&chain);
    // Not by a stranger, not by an admin with every right, not by its owner, the service's own account.
    for who in [mallory, bob, alice, CHAT] {
        no(by!(chain, who).closeRoom(own()).get(), "the network's room is not closed");
        no(by!(chain, who).setPrivate(own(), true).get(), "the network's room is public");
        no(by!(chain, who).setPrivate(own(), false).get(), "the network's room is public");
        no(by!(chain, who).handOver(own(), alice).get(), "the network's room is not handed over");
        // Everybody is in it: nobody joins, by request or by link, and nobody leaves; so it has no links and no requests.
        no(by!(chain, who).joinRoom(own()).get(), EVERYONE);
        no(by!(chain, who).leaveRoom(own()).get(), EVERYONE);
        no(by!(chain, who).joinByLink(own(), fake_id(1), vec![1; 64]).get(), EVERYONE);
        no(by!(chain, who).makeLink(own(), fake_id(1), s(""), None, None).get(), "a public room is joined by anybody: it has no invite links and no requests");
        no(by!(chain, who).setRequests(own(), true).get(), "a public room is joined by anybody: it has no invite links and no requests");
        no(by!(chain, who).createRoom(own(), s("Mine"), s(""), vec![], 0, false, None).get(), "room name is reserved");
    }
    no(by!(chain, CHAT).setInvite(own(), chat_wire::invite::OWNER).get(), "a public room is joined by anybody: nobody invites");
    // It has no title and no picture of its own, whoever edits it.
    for who in [alice, CHAT] {
        no(by!(chain, who).editRoom(own(), s("Everyone"), s(""), vec![], 0).get(), "the network's room has no title or picture of its own");
        no(by!(chain, who).editRoom(own(), s(""), s(""), picture(1), 0).get(), "the network's room has no title or picture of its own");
    }
    assert_eq!(room(&chain, DEFAULT), before);
    assert_eq!(told(&chain), vec![]);
    // Everything else is as for any room: its owner names admins (any account: it has no members), who govern it.
    no(by!(chain, bob).ban(own(), mallory, s(""), None).get(), &needs(rights::BAN));
    no(admin(&chain, CHAT, DEFAULT, account!("nobody"), rights::BAN), NO_ACCOUNT);
    admin(&chain, alice, DEFAULT, bob, rights::BAN)?;
    by!(chain, alice).editRoom(own(), s(""), s("The whole network"), vec![], 120).get()?;
    by!(chain, alice).setModes(own(), false, 10, 1, 0, 0, 0, 2, 0).get()?;
    by!(chain, bob).ban(own(), mallory, s("noise"), Some(now(&chain) + 60)).get()?;
    by!(chain, bob).mute(own(), account!("nobody"), now(&chain) + 60).get()?;
    no(by!(chain, bob).ban(own(), CHAT, s(""), None).get(), "the owner cannot be banned");
    let row = room(&chain, DEFAULT);
    assert_eq!((row.description.as_str(), row.accent, row.slow, row.bans, row.admins, row.members, row.owner), ("The whole network", 120, 10, 1, 2, 0, CHAT));
    assert_eq!(standing(&chain, DEFAULT, CHAT), standing_of(serde_json::json!({"owner": true, "rights": rights::ALL})));
    assert_eq!(standing(&chain, DEFAULT, bob), standing_of(serde_json::json!({"rights": rights::BAN})));
    // What has ended in it is swept like anywhere; an open room loses nothing else to a sweep.
    pass(&chain, 60);
    by!(chain, mallory).sweepRoom(own(), 64).get()?;
    assert_eq!((ban_rows(&chain, DEFAULT), mute_rows(&chain, DEFAULT), room(&chain, DEFAULT).admins), (vec![], vec![], 2));
    // It is listed by name, and is in no featured order.
    create(&chain, alice, "every")?;
    create(&chain, alice, "everyone-else")?;
    assert_eq!(texts(&list(&chain, None, "rooms", "", "name", 50), "name"), vec!["every", "everyone", "everyone-else"]);
    assert_eq!(texts(&list(&chain, None, "featuredRooms", "", "name", 50), "name"), vec!["everyone-else", "every"], "the newer first");
    assert_eq!(rooms_agree(&chain).len(), 2);
    Ok(())
}

// ----------------------------------------------------- joining and closing

#[psibase::test_case(packages("Chat"))]
fn an_account_joins_and_leaves_a_public_room(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    create(&chain, alice, "lobby")?;
    told(&chain);
    no(join(&chain, alice, "lobby"), "already a member");
    let at = now(&chain);
    join(&chain, bob, "lobby")?;
    assert_eq!(chain.open::<Member, MemberTable>().get_index_pk().get(&(s("lobby"), bob)), Some(Member { room: s("lobby"), account: bob, at }));
    assert_eq!(told(&chain), vec![member_event("lobby", bob, true, 2), standing_event("lobby", bob)]);
    no(join(&chain, bob, "lobby"), "already a member");
    join(&chain, carol, "lobby")?;
    assert_eq!((room(&chain, "lobby").members, member_rows(&chain, "lobby")), (3, vec![alice, bob, carol]));
    assert_eq!(chain.open::<Featured, FeaturedTable>().get_index_pk().iter().collect::<Vec<_>>(), vec![crate::featured(3, room(&chain, "lobby").created, "lobby")]);
    // ANY ACCOUNT OF THE NETWORK JOINS BY ITSELF: mallory, who is nothing to anybody here. No invitation, no
    // request, nobody's approval: a member at once.
    join(&chain, mallory, "lobby")?;
    assert!(member_rows(&chain, "lobby").contains(&mallory));
    assert_eq!((request_rows(&chain, "lobby"), room(&chain, "lobby").requests, standing(&chain, "lobby", mallory)), (vec![], false, standing_of(serde_json::json!({"member": true}))));
    by!(chain, mallory).leaveRoom(s("lobby")).get()?;
    // THE BAN IS WHAT KEEPS AN ACCOUNT OUT, and nothing else does: banned, it is refused and no request is made;
    // the ban lifted, it joins again.
    by!(chain, alice).ban(s("lobby"), mallory, s(""), None).get()?;
    no(join(&chain, mallory, "lobby"), "banned");
    assert_eq!((request_rows(&chain, "lobby"), member_rows(&chain, "lobby")), (vec![], vec![alice, bob, carol]));
    by!(chain, alice).unban(s("lobby"), mallory).get()?;
    join(&chain, mallory, "lobby")?;
    by!(chain, mallory).leaveRoom(s("lobby")).get()?;
    told(&chain);
    by!(chain, bob).leaveRoom(s("lobby")).get()?;
    assert_eq!(told(&chain), vec![member_event("lobby", bob, false, 2), standing_event("lobby", bob)]);
    no(by!(chain, bob).leaveRoom(s("lobby")).get(), "not a member, and no request waits");
    no(by!(chain, alice).leaveRoom(s("lobby")).get(), "the owner cannot leave: hand the room over, or close it");
    no(by!(chain, mallory).leaveRoom(s("nosuchroom")).get(), NO_ROOM);
    assert_eq!(member_rows(&chain, "lobby"), vec![alice, carol]);
    // The members, a page at a time.
    let more = crowd(&chain, 7)?;
    for who in &more {
        join(&chain, *who, "lobby")?;
    }
    let asked = list(&chain, None, "roomMembers", "name: \"lobby\"", "room account at", 4);
    assert_eq!(texts(&asked, "account"), names_of(&member_rows(&chain, "lobby")));
    assert_eq!(asked.len(), 9);
    rooms_agree(&chain);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn only_the_owner_closes_a_room_which_is_gone_at_once_and_whose_name_is_free_when_its_rows_are_swept(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let dave = crowd(&chain, 1)?[0];
    create(&chain, alice, "lobby")?;
    create(&chain, bob, "other")?;
    join(&chain, bob, "lobby")?;
    join(&chain, carol, "lobby")?;
    admin(&chain, alice, "lobby", bob, rights::ALL)?;
    by!(chain, alice).ban(s("lobby"), dave, s(""), None).get()?;
    by!(chain, alice).mute(s("lobby"), carol, now(&chain) + 100).get()?;
    // (Made invite-only with its member rows still there, so that the closed room has a row of every kind.)
    by!(chain, alice).setPrivate(s("lobby"), true).get()?;
    by!(chain, alice).makeLink(s("lobby"), fake_id(1), s(""), None, None).get()?;
    by!(chain, alice).setRequests(s("lobby"), true).get()?;
    no(by!(chain, bob).closeRoom(s("lobby")).get(), OWNER_ONLY);
    no(by!(chain, mallory).closeRoom(s("lobby")).get(), OWNER_ONLY);
    told(&chain);
    by!(chain, alice).closeRoom(s("lobby")).get()?;
    // Told once, to everybody: the name and that it is gone.
    assert_eq!(told(&chain), vec![(Audience::Public, Event::RoomChanged(events::RoomChanged { name: s("lobby"), ..Default::default() }))]);
    // Gone to every action but the sweep.
    no(join(&chain, carol, "lobby"), NO_ROOM);
    no(by!(chain, alice).closeRoom(s("lobby")).get(), NO_ROOM);
    no(by!(chain, alice).editRoom(s("lobby"), s("T"), s(""), vec![], 0).get(), NO_ROOM);
    no(by!(chain, bob).leaveRoom(s("lobby")).get(), NO_ROOM);
    no(by!(chain, alice).unban(s("lobby"), dave).get(), NO_ROOM);
    // Gone to every query, while its rows lie there.
    assert!(room_asked(&chain, "lobby").is_null());
    assert!(standing(&chain, "lobby", alice).is_null());
    for field in ["roomAdmins", "roomMembers", "roomBans", "roomMutes", "roomLinks", "roomRequests", "roomLog"] {
        assert_eq!(list_page(&chain, None, field, "name: \"lobby\"", "room").0.len(), 0, "{field}");
    }
    assert_eq!(texts(&list(&chain, None, "rooms", "", "name", 50), "name"), vec![DEFAULT, "other"]);
    assert_eq!(texts(&list(&chain, None, "featuredRooms", "", "name", 50), "name"), vec!["other"]);
    assert_eq!(texts(&list(&chain, Some(bob), "myRooms", "user: \"bob\"", "room { name }", 50).iter().map(|node| node["room"].clone()).collect::<Vec<_>>(), "name"), vec!["other"]);
    assert_eq!((member_rows(&chain, "lobby").len(), admin_rows(&chain, "lobby").len(), ban_rows(&chain, "lobby").len(), mute_rows(&chain, "lobby").len(), link_rows(&chain, "lobby").len()), (3, 1, 1, 1, 1));
    // The name is not free until every row is gone: no old ban, admin or member attaches to a new room.
    no(create(&chain, carol, "lobby"), "room name is being cleared: sweepRoom first");
    let rows = 3 + 1 + 1 + 1 + 1 + log_rows(&chain, "lobby").len();
    // Anybody sweeps, a few rows at a time: members first, and the room's own row last.
    by!(chain, mallory).sweepRoom(s("lobby"), 3).get()?;
    assert_eq!((member_rows(&chain, "lobby").len(), admin_rows(&chain, "lobby").len()), (0, 1));
    by!(chain, mallory).sweepRoom(s("lobby"), (rows - 3) as u8).get()?;
    assert!(room_row(&chain, "lobby").is_some_and(|row| row.closed), "every row but its own");
    assert_eq!((ban_rows(&chain, "lobby").len(), mute_rows(&chain, "lobby").len(), link_rows(&chain, "lobby").len(), log_rows(&chain, "lobby").len()), (0, 0, 0, 0));
    no(create(&chain, carol, "lobby"), "room name is being cleared");
    by!(chain, mallory).sweepRoom(s("lobby"), 1).get()?;
    assert_eq!(room_row(&chain, "lobby"), None);
    no(by!(chain, mallory).sweepRoom(s("lobby"), 1).get(), NO_ROOM);
    // A new room of the name is new: carol's, with nobody of the old one in it or banned from it.
    create(&chain, carol, "lobby")?;
    let row = room(&chain, "lobby");
    assert_eq!((row.owner, row.members, row.admins, row.bans, row.log_next, row.requests), (carol, 1, 0, 0, 1, false));
    join(&chain, dave, "lobby")?;
    assert_eq!(rooms_agree(&chain).len(), 2);
    Ok(())
}

// ----------------------------------------------------------------- storage

/// WHO PAYS AND WHO IS CREDITED. A transaction is settled by the chain
/// with its sender for what its actions stored and freed (the figures the
/// node gives the resource service, read from the trace). So the test
/// observes, for each transaction: whose it was, the bytes its rows added,
/// and the bytes of the rows it removed.
///
/// A room is given one or two rows of every kind, each written by a known
/// account in a transaction of its own; then it is closed and an account
/// that wrote none of them sweeps it ONE ROW AT A TIME, which gives what
/// each single row held. Every writer's transaction is then checked
/// against the rows it wrote, every sweep against the row it removed, and
/// the whole against itself: what was ever added is what was ever removed.
#[psibase::test_case(packages("Chat"))]
fn whoever_writes_a_row_pays_for_it_and_whoever_removes_it_is_credited(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let more = crowd(&chain, 6)?;
    let (dave, erin, frank, gina, hank, ivan) = (more[0], more[1], more[2], more[3], more[4], more[5]);
    let later = now(&chain) + 1_000_000;
    let name = || s("lobby");
    let mut total = (0i64, 0i64);
    macro_rules! pay {
        ($call:expr) => {{
            let (added, removed) = paid!($call);
            total = (total.0 + added, total.1 + removed);
            (added, removed)
        }};
    }
    // THE WRITERS. (Every governing action also writes its log entry, and whatever changes `members` replaces the featured row.)
    let made = pay!(by!(chain, alice).createRoom(name(), s("Lobby"), s(""), vec![], 0, false, None)); // room, featured, member(alice), log 0
    let bob_in = pay!(by!(chain, bob).joinRoom(name())); // member(bob); featured replaced
    let carol_in = pay!(by!(chain, carol).joinRoom(name())); // member(carol); featured replaced
    let bob_admin = pay!(by!(chain, alice).setAdmin(name(), bob, rights::ALL, s(""))); // admin(bob), log 1
    let carol_admin = pay!(by!(chain, alice).setAdmin(name(), carol, rights::ALL, s(""))); // admin(carol), log 2
    let ban_dave = pay!(by!(chain, bob).ban(name(), dave, s("x"), Some(later))); // ban(dave), log 3
    let ban_erin = pay!(by!(chain, bob).ban(name(), erin, s("x"), Some(later))); // ban(erin), log 4
    let mute_frank = pay!(by!(chain, bob).mute(name(), frank, later)); // mute(frank), log 5
    let mute_gina = pay!(by!(chain, bob).mute(name(), gina, later)); // mute(gina), log 6
    // Each wrote, and freed nothing but the featured row it replaced.
    for (what, (added, removed)) in [("made", made), ("admin", bob_admin), ("ban", ban_dave), ("mute", mute_frank)] {
        assert!(added > 0 && removed == 0, "{what}: +{added} -{removed}");
    }
    let featured = bob_in.1;
    assert!(featured > 0 && carol_in.1 == featured, "a join replaces the room's place in the featured order: {bob_in:?} {carol_in:?}");
    let member = bob_in.0 - featured;
    assert_eq!((carol_in.0 - featured, ban_dave, mute_frank, bob_admin), (member, ban_erin, mute_gina, carol_admin), "rows of one kind and size cost the same, whoever writes them");

    // THE REMOVERS, each an account that did not write the row it removes; what each is credited is what the row held.
    // unban, by carol, of the ban bob wrote: the ban row freed, her log entry written.
    let unban = pay!(by!(chain, carol).unban(name(), erin));
    // unmute, by carol, of the mute bob wrote.
    let unmute = pay!(by!(chain, carol).unmute(name(), gina));
    // a join and a leaving, by hank: his member row written and freed, the featured row replaced each time.
    assert_eq!(pay!(by!(chain, hank).joinRoom(name())), (member + featured, featured));
    let leave = pay!(by!(chain, hank).leaveRoom(name()));
    assert_eq!(leave, (featured, member + featured));
    // resign, by carol, of the admin row alice wrote for her.
    let resign = pay!(by!(chain, carol).resign(name()));
    // a ban of bob by alice: his admin row (alice's) and his member row (his own) freed to alice.
    let ban_bob = pay!(by!(chain, alice).ban(name(), bob, s("x"), Some(later)));
    // an ended ban and an ended mute, swept by mallory.
    pass(&chain, 1_000_000);
    let swept_ended = pay!(by!(chain, mallory).sweepRoom(name(), 64));
    assert_eq!((ban_rows(&chain, "lobby"), mute_rows(&chain, "lobby")), (vec![], vec![]));
    assert_eq!(swept_ended.0, 0);
    // the room made invite-only: the member rows (alice's, carol's) are swept by mallory, one at a time.
    let private = pay!(by!(chain, alice).setPrivate(name(), true));
    assert_eq!(private.1, featured, "an invite-only room has no place in the featured order: its row is freed to the owner");
    for _ in 0..2 {
        assert_eq!(pay!(by!(chain, mallory).sweepRoom(name(), 1)), (0, member), "mallory is credited a member row somebody else paid for");
    }
    assert_eq!(member_rows(&chain, "lobby"), vec![]);

    // INVITE-ONLY: links and requests.
    let again = pay!(by!(chain, alice).setAdmin(name(), carol, rights::ALL, s(""))); // admin(carol), as before
    let link_one = pay!(by!(chain, alice).makeLink(name(), fake_id(1), s(""), None, None)); // link 1
    let _link_two = pay!(by!(chain, alice).makeLink(name(), fake_id(2), s(""), None, None)); // link 2
    let _requests_on = pay!(by!(chain, alice).setRequests(name(), true));
    let hank_asks = pay!(by!(chain, hank).joinRoom(name())); // request(hank)
    let ivan_asks = pay!(by!(chain, ivan).joinRoom(name())); // request(ivan)
    for (what, (added, removed)) in [("link", link_one), ("request", hank_asks)] {
        assert!(added > 0 && removed == 0, "{what}: +{added} -{removed}");
    }
    assert_eq!(hank_asks, ivan_asks);
    let (request, _) = hank_asks;
    // deny, by carol, of the request ivan wrote.
    let deny = pay!(by!(chain, carol).deny(name(), ivan));
    assert_eq!(deny.1, request, "carol is credited the request ivan paid for");
    // approve, by carol, of the request hank wrote: the request freed, and nothing written but her log entry.
    let approve = pay!(by!(chain, carol).approve(name(), hank));
    assert_eq!(approve.1, request, "carol is credited the request hank paid for");
    // revoke, then sweep: revoking frees nothing (the row stays, marked); the sweep a day on, by mallory, frees the link.
    let revoke = pay!(by!(chain, alice).revokeLink(name(), fake_id(2)));
    assert_eq!(revoke.1, 0);
    pass(&chain, DAY);
    let swept_link = pay!(by!(chain, mallory).sweepRoom(name(), 64));
    assert!(swept_link.0 == 0 && swept_link.1 > 0 && link_rows(&chain, "lobby").len() == 1, "{swept_link:?}");
    let link = swept_link.1;

    // THE CLOSED ROOM, one row at a time: every kind of row that is left, each credited to mallory, who wrote none.
    let dave_out = pay!(by!(chain, alice).ban(name(), dave, s("x"), None)); // ban(dave)
    let frank_muted = pay!(by!(chain, alice).mute(name(), frank, now(&chain) + 500)); // mute(frank)
    let erin_asks = pay!(by!(chain, erin).joinRoom(name())); // request(erin): requests are on
    assert_eq!(erin_asks, (request, 0));
    let closed = pay!(by!(chain, alice).closeRoom(name()));
    let entries = log_rows(&chain, "lobby");
    let mut swept = Vec::new();
    while room_row(&chain, "lobby").is_some() {
        let one = pay!(by!(chain, mallory).sweepRoom(name(), 1));
        assert!(one.0 == 0 && one.1 > 0, "a sweep writes nothing and is credited a row: {one:?}");
        swept.push(one.1);
    }
    // In the order of the sweep: admin(carol), ban(dave), mute(frank), link 1, request(erin), the log's entries, the room.
    assert_eq!(swept.len(), 5 + entries.len() + 1);
    let (admin_row, ban_row, mute_row, link_row, request_row) = (swept[0], swept[1], swept[2], swept[3], swept[4]);
    let log_cost: Vec<i64> = swept[5..5 + entries.len()].to_vec();
    let room_cost = *swept.last().unwrap();
    let cost_of = |kind: Kind, subject: Option<AccountNumber>, nth: usize| {
        let at = entries.iter().enumerate().filter(|(_, row)| row.kind == kind as u8 && row.subject == subject).nth(nth).unwrap_or_else(|| panic!("no entry {kind:?} {subject:?}")).0;
        log_cost[at]
    };
    assert_eq!((link_row, request_row), (link, request), "a row costs what it cost, whoever is credited it");
    // Each writer's transaction was its rows: the row of its kind, and its log entry.
    assert_eq!(again.0, admin_row + cost_of(Kind::AdminSet, Some(carol), 1));
    assert_eq!(carol_admin.0, admin_row + cost_of(Kind::AdminSet, Some(carol), 0));
    assert_eq!(bob_admin.0, admin_row + cost_of(Kind::AdminSet, Some(bob), 0));
    assert_eq!(dave_out.0, ban_row + cost_of(Kind::Banned, Some(dave), 1));
    assert_eq!(frank_muted.0, mute_row + cost_of(Kind::Muted, Some(frank), 1));
    assert_eq!(link_one.0, link + cost_of(Kind::LinkMade, None, 0));
    assert_eq!(made.0, room_cost + featured + member + cost_of(Kind::Created, None, 0), "the maker paid for the room, its place, its own membership and the first entry");
    // Each remover's transaction: the row it removed credited, its own log entry paid.
    assert_eq!(unban, (cost_of(Kind::Unbanned, Some(erin), 0), ban_erin.0 - cost_of(Kind::Banned, Some(erin), 0)), "carol is credited the ban bob paid for");
    assert_eq!(unmute, (cost_of(Kind::Unmuted, Some(gina), 0), mute_gina.0 - cost_of(Kind::Muted, Some(gina), 0)), "carol is credited the mute bob paid for");
    assert_eq!(unmute.1, mute_row);
    assert_eq!(deny.0, cost_of(Kind::Denied, Some(ivan), 0));
    assert_eq!(approve.0, cost_of(Kind::Approved, Some(hank), 0), "and pays for her log entry, nothing else");
    assert_eq!(resign, (cost_of(Kind::Resigned, Some(carol), 0), admin_row), "carol is credited the admin row alice paid for");
    assert_eq!(ban_bob.1, admin_row + member + featured, "alice is credited bob's admin row and the member row bob paid for");
    assert_eq!(swept_ended.1, (ban_dave.0 - cost_of(Kind::Banned, Some(dave), 0)) + ban_bob.0 - featured - cost_of(Kind::Banned, Some(bob), 0) + mute_row, "mallory is credited the two ended bans and the ended mute");
    assert_eq!(closed, (cost_of(Kind::Closed, None, 0), 0), "an invite-only room has no featured row to free at its closing");
    // And the whole: every byte anybody was charged for a row of this room, somebody was credited.
    println!(
        "ROOM-STORAGE billed bytes: room {room_cost}, featured {featured}, member {member}, admin {admin_row}, ban {ban_row} (no end, reason of 1), mute {mute_row}, link {link}, request {request}, log entries {:?}; in all +{} -{}",
        log_cost, total.0, total.1
    );
    assert_eq!(total.0, total.1, "added in all, removed in all");
    assert!(chain.open::<LogEntry, LogTable>().get_index_pk().iter().all(|row| row.room != "lobby"));
    rooms_agree(&chain);
    Ok(())
}

// ----------------------------------------------------------------- queries

#[psibase::test_case(packages("Chat"))]
fn standing_says_what_an_account_is_to_a_room_in_each_state(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let more = crowd(&chain, 3)?;
    let (dave, erin, frank) = (more[0], more[1], more[2]);
    create(&chain, alice, "lobby")?;
    let at = now(&chain);
    let of = |account: AccountNumber| standing(&chain, "lobby", account);
    let is = |with: serde_json::Value| standing_of(with);
    // Nothing to the room: two accounts, and a name that is no account.
    for nobody in [bob, mallory, account!("nobody")] {
        assert_eq!(of(nobody), is(serde_json::json!({})));
    }
    // The owner: every right, a member, no title.
    assert_eq!(of(alice), is(serde_json::json!({"owner": true, "rights": 127, "member": true})));
    // A member.
    join(&chain, bob, "lobby")?;
    assert_eq!(of(bob), is(serde_json::json!({"member": true})));
    // An admin: its rights and its title.
    by!(chain, alice).setAdmin(s("lobby"), bob, rights::MODERATOR, s("Mod")).get()?;
    assert_eq!(of(bob), is(serde_json::json!({"member": true, "rights": 14, "title": "Mod"})));
    // Muted until a time: a member still.
    by!(chain, alice).mute(s("lobby"), bob, at + 100).get()?;
    assert_eq!(of(bob), is(serde_json::json!({"member": true, "rights": 14, "title": "Mod", "mutedUntil": at + 100})));
    // Banned with no end: no member, no admin; the reason.
    join(&chain, carol, "lobby")?;
    by!(chain, alice).ban(s("lobby"), carol, s("spam"), None).get()?;
    assert_eq!(of(carol), is(serde_json::json!({"banned": true, "banReason": "spam"})));
    // Banned until a time.
    by!(chain, alice).ban(s("lobby"), dave, s("cool off"), Some(at + 100)).get()?;
    assert_eq!(of(dave), is(serde_json::json!({"banned": true, "bannedUntil": at + 100, "banReason": "cool off"})));
    // Asking to join (an invite-only room that takes requests).
    create_private(&chain, alice, "attic")?;
    by!(chain, alice).setRequests(s("attic"), true).get()?;
    join(&chain, erin, "attic")?;
    assert_eq!(standing(&chain, "attic", erin), is(serde_json::json!({"requested": true})));
    // Asking, and muted meanwhile.
    by!(chain, alice).mute(s("attic"), erin, at + 100).get()?;
    assert_eq!(standing(&chain, "attic", erin), is(serde_json::json!({"requested": true, "mutedUntil": at + 100})));
    // When the times have passed: the ban and the mutes bind nobody, though their rows are there.
    pass(&chain, 100);
    assert_eq!((ban_rows(&chain, "lobby").len(), mute_rows(&chain, "lobby").len(), mute_rows(&chain, "attic").len()), (2, 1, 1));
    assert_eq!(of(dave), is(serde_json::json!({})));
    assert_eq!(of(bob), is(serde_json::json!({"member": true, "rights": 14, "title": "Mod"})));
    assert_eq!(standing(&chain, "attic", erin), is(serde_json::json!({"requested": true})));
    assert_eq!(of(carol), is(serde_json::json!({"banned": true, "banReason": "spam"})));
    // A private room: an admin's rights and a request are known; who is in it is not.
    create_private(&chain, alice, "cellar")?;
    by!(chain, alice).setAdmin(s("cellar"), frank, rights::INVITE, s("Door")).get()?;
    assert_eq!(standing(&chain, "cellar", alice), is(serde_json::json!({"owner": true, "rights": 127})));
    assert_eq!(standing(&chain, "cellar", frank), is(serde_json::json!({"rights": 8, "title": "Door"})));
    // No room, no standing.
    assert!(standing(&chain, "nosuchroom", alice).is_null());
    assert!(standing(&chain, "No Room", alice).is_null());
    // It is public: asked as anybody, signed in or not.
    let asked = answer(&chain, Some(mallory), &format!("query {{ standing(name: \"lobby\", account: \"carol\") {{ {STANDING_FIELDS} }} }}"))["standing"].clone();
    assert_eq!(asked, of(carol));
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_rooms_lists_are_public_and_an_accounts_rooms_are_its_own(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let dave = crowd(&chain, 1)?[0];
    // bob: owner of `bobs`, admin of `cellar` (invite-only), member of `lobby`, asking to join `quiet` (invite-only); nothing to `zoo`.
    create(&chain, alice, "lobby")?;
    create(&chain, bob, "bobs")?;
    create_private(&chain, alice, "cellar")?;
    create_private(&chain, alice, "quiet")?;
    create(&chain, alice, "zoo")?;
    join(&chain, bob, "lobby")?;
    by!(chain, alice).setAdmin(s("cellar"), bob, rights::MODERATOR, s("Mod")).get()?;
    by!(chain, alice).setRequests(s("quiet"), true).get()?;
    join(&chain, bob, "quiet")?;
    let at = now(&chain);
    by!(chain, alice).setAdmin(s("lobby"), bob, rights::BAN, s("B")).get()?;
    by!(chain, bob).ban(s("lobby"), carol, s("why"), Some(at + 50)).get()?;
    by!(chain, bob).ban(s("lobby"), dave, s(""), None).get()?;
    by!(chain, bob).mute(s("lobby"), mallory, at + 60).get()?;
    // (Each was written in a block of its own, a second after the one before.)
    let (banned_at, muted_at) = (ban_rows(&chain, "lobby").iter().map(|row| row.at).collect::<Vec<_>>(), mute_rows(&chain, "lobby")[0].at);
    assert!(banned_at[0] > at && banned_at[1] > banned_at[0] && muted_at > banned_at[1]);

    // The lists of a room: every field, to anybody.
    let admins = list(&chain, None, "roomAdmins", "name: \"lobby\"", "room account rights title by at", 50);
    assert_eq!(admins, vec![serde_json::json!({"room": "lobby", "account": "bob", "rights": 4, "title": "B", "by": "alice", "at": at})]);
    let bans = list(&chain, Some(mallory), "roomBans", "name: \"lobby\"", "room account by reason until at", 1);
    assert_eq!(
        bans,
        vec![serde_json::json!({"room": "lobby", "account": "carol", "by": "bob", "reason": "why", "until": at + 50, "at": banned_at[0]}), serde_json::json!({"room": "lobby", "account": dave.to_string(), "by": "bob", "reason": "", "until": null, "at": banned_at[1]})]
    );
    let mutes = list(&chain, None, "roomMutes", "name: \"lobby\"", "room account by until at", 50);
    assert_eq!(mutes, vec![serde_json::json!({"room": "lobby", "account": "mallory", "by": "bob", "until": at + 60, "at": muted_at})]);
    let requests = list(&chain, None, "roomRequests", "name: \"quiet\"", "room account link at", 50);
    assert_eq!(requests.len(), 1);
    assert_eq!((requests[0]["account"].as_str(), requests[0]["link"].as_str()), (Some("bob"), Some("")));
    let members = list(&chain, None, "roomMembers", "name: \"lobby\"", "account", 50);
    assert_eq!(texts(&members, "account"), names_of(&[alice, bob]));
    // Of no room: empty. A cursor that is none: refused.
    for field in ["roomAdmins", "roomMembers", "roomBans", "roomMutes", "roomRequests", "roomLinks"] {
        assert_eq!(list_page(&chain, None, field, "name: \"nosuchroom\"", "room").0.len(), 0, "{field}");
        let reply = ask(&chain, None, &format!("query {{ {field}(name: \"lobby\", after: \"zz\") {{ edges {{ cursor }} }} }}"));
        assert!(reply["errors"].to_string().contains("not a cursor of this list"), "{field}: {reply}");
    }

    // AN ACCOUNT'S ROOMS: those it owns, is an admin of, is a member of or asks to join; each once, by name, with its standing.
    let mine = list(&chain, Some(bob), "myRooms", "user: \"bob\"", &format!("room {{ name private }} standing {{ {STANDING_FIELDS} }}"), 2);
    let names: Vec<&str> = mine.iter().map(|node| node["room"]["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["bobs", "cellar", "lobby", "quiet"]);
    assert_eq!(mine[0]["standing"], standing_of(serde_json::json!({"owner": true, "rights": 127, "member": true})));
    assert_eq!(mine[1]["standing"], standing_of(serde_json::json!({"rights": 14, "title": "Mod"})));
    assert_eq!(mine[2]["standing"], standing_of(serde_json::json!({"member": true, "rights": 4, "title": "B"})));
    assert_eq!(mine[3]["standing"], standing_of(serde_json::json!({"requested": true})));
    assert_eq!(mine[1]["room"]["private"], true);
    // The owner of several, in one page and in pages of one.
    for size in [1, 50] {
        let hers = list(&chain, Some(alice), "myRooms", "user: \"alice\"", "room { name }", size);
        assert_eq!(hers.iter().map(|node| node["room"]["name"].as_str().unwrap()).collect::<Vec<_>>(), vec!["cellar", "lobby", "quiet", "zoo"]);
    }
    assert_eq!(list(&chain, Some(carol), "myRooms", "user: \"carol\"", "room { name }", 50).len(), 0, "a banned account's rooms do not hold the room");
    // The user only: the same refusal to anybody else, and to nobody.
    for asker in [None, Some(alice), Some(mallory)] {
        let reply = ask(&chain, asker, "query { myRooms(user: \"bob\") { edges { cursor } } }");
        assert!(reply["errors"].to_string().contains("permission denied: this is answered to 'bob' only"), "{reply}");
    }
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn public_rooms_are_listed_searched_and_featured_a_bounded_page_at_a_time(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    for name in ["music", "music-box", "musicians", "art", "mus"] {
        create(&chain, alice, name)?;
        pass(&chain, 10);
    }
    create_private(&chain, alice, "music-secret")?;
    create(&chain, alice, "gone")?;
    by!(chain, alice).closeRoom(s("gone")).get()?;
    join(&chain, bob, "art")?;
    join(&chain, carol, "art")?;
    join(&chain, bob, "musicians")?;
    // By name: the public rooms that are open, the network's own among them; private and closed ones left out.
    for size in [1, 2, 50] {
        assert_eq!(texts(&list(&chain, None, "rooms", "", "name", size), "name"), vec!["art", "everyone", "mus", "music", "music-box", "musicians"], "{size}");
        assert_eq!(texts(&list(&chain, None, "searchRooms", "prefix: \"music\"", "name", size), "name"), vec!["music", "music-box", "musicians"], "{size}");
    }
    assert_eq!(texts(&list(&chain, None, "searchRooms", "prefix: \"\"", "name", 50), "name").len(), 6);
    assert_eq!(texts(&list(&chain, None, "searchRooms", "prefix: \"zzz\"", "name", 50), "name").len(), 0);
    let reply = ask(&chain, None, "query { searchRooms(prefix: \"No Such\") { edges { cursor } } }");
    assert!(reply["errors"].to_string().contains("a prefix is at most 32 characters of a room name"));
    // Every field of a listed room is the row's.
    let (rows, _) = list_page(&chain, None, "rooms", "first: 1", ROOM_FIELDS);
    let mut first = rows[0].clone();
    for field in ["logFirst", "logNext"] {
        first[field] = number(&first[field]).into();
    }
    assert_eq!(first, room_json(&room(&chain, "art")));
    // Featured: most members first, then the newest, then by name; never the network's own, a private or a closed one.
    for size in [1, 2, 50] {
        assert_eq!(texts(&list(&chain, None, "featuredRooms", "", "name", size), "name"), vec!["art", "musicians", "mus", "music-box", "music"], "{size}");
    }
    // A page: 50 at most, 25 if not said.
    for n in 0..55 {
        create(&chain, alice, &format!("room-{n:02}"))?;
    }
    assert_eq!(list_page(&chain, None, "rooms", "", "name").0.len(), 25);
    assert_eq!(list_page(&chain, None, "rooms", "first: 500", "name").0.len(), 50);
    assert_eq!(list_page(&chain, None, "featuredRooms", "first: 500", "name").0.len(), 50);
    assert_eq!(list_page(&chain, None, "rooms", "first: 0", "name").0.len(), 0);
    assert_eq!(list(&chain, None, "rooms", "", "name", 50).len(), 61);
    let reply = ask(&chain, None, "query { rooms(after: \"Not A Name\") { edges { cursor } } }");
    assert!(reply["errors"].to_string().contains("not a cursor of this list"));
    rooms_agree(&chain);
    Ok(())
}
