use crate::chain::Act;
use crate::events::Event;
use crate::keys;
use crate::rows::*;
use crate::store::{get, has, page, Mem, Slice};

const ALICE: Account = 1001;
const BOB: Account = 1002;
const CAROL: Account = 1003;
const MALLORY: Account = 1004;

fn text(words: &str) -> Body {
    Body {
        brotli: false,
        text_len: words.len() as u16,
        bytes: words.as_bytes().to_vec(),
    }
}

fn act(store: &mut Mem, sender: Account, now: u32) -> Act<'_, Mem> {
    Act::new(store, sender, now)
}

/// A public, open community of alice's with bob and carol in it.
fn forum() -> (Mem, u32) {
    let mut store = Mem::default();
    let id = act(&mut store, ALICE, 100)
        .create_community(
            "psibase-dev".into(),
            0,
            210,
            "ψ".into(),
            "psibase dev".into(),
            "Building on psibase".into(),
        )
        .unwrap();
    act(&mut store, BOB, 101).join(id).unwrap();
    act(&mut store, CAROL, 102).join(id).unwrap();
    (store, id)
}

#[test]
fn keys_are_fixed_width_and_sort_as_their_fields() {
    assert_eq!(
        keys::post(1, 2, 3),
        [0, 25, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 3]
    );
    assert!(keys::post(1, 2, 3).starts_with(&keys::posts_of(1, 2)));
    assert!(
        keys::latest(1, 1, 200, 7) < keys::latest(1, 1, 100, 3),
        "newest activity first"
    );
    assert!(keys::by_size(50, 9) < keys::by_size(2, 1), "largest first");
    assert_eq!(
        keys::rest::<(u32, u32)>(&keys::like(1, 2, 3, 4)[..], &keys::likes_of(1, 2, 3)).map(|_| ()),
        None
    );
    assert_eq!(
        keys::rest::<u32>(&keys::like(1, 2, 3, 4), &keys::likes_of(1, 2, 3)),
        Some(4)
    );
}

#[test]
fn hot_rows_are_fixed_and_small() {
    assert_eq!(
        psio::to_pssz(&Member {
            member_no: 7,
            role: 1,
            standing: 0,
            until: 9
        })
        .len(),
        10
    );
    assert_eq!(psio::to_pssz(&Stats::default()).len(), 20);
    assert_eq!(psio::to_pssz(&MemberStats::default()).len(), 20);
    assert_eq!(psio::to_pssz(&TopicStats::default()).len(), 31);
    assert_eq!(psio::to_pssz(&PostStats::default()).len(), 8);
    assert_eq!(psio::to_pssz(&CategoryStats::default()).len(), 4);
    assert_eq!(psio::to_pssz(&MemberDir::default()).len(), 9);
    assert_eq!(psio::to_pssz(&Notif::default()).len(), 15);
    // Bounds are enforced by the encoder.
    assert!(psio::try_to_pssz(&Topic {
        title: "x".repeat(201),
        ..Default::default()
    })
    .is_err());
}

#[test]
fn creating_joining_and_the_directory() {
    let (mut store, id) = forum();
    assert_eq!(id, 1);
    let about: Community = get(&store, &keys::community(id)).unwrap();
    assert_eq!((about.owner, about.next_member), (ALICE, 4));
    assert_eq!(get::<u32>(&store, &keys::by_slug("psibase-dev")), Some(1));
    assert_eq!(get::<Stats>(&store, &keys::stats(id)).unwrap().members, 3);
    assert!(has(&store, &keys::by_size(3, id)) && !has(&store, &keys::by_size(2, id)));
    assert_eq!(
        get::<MemberDir>(&store, &keys::member_dir(id, 2)).unwrap(),
        MemberDir {
            account: BOB,
            role: role::MEMBER
        }
    );
    assert!(has(&store, &keys::staff(id, 1)));
    assert_eq!(act(&mut store, BOB, 103).join(id), Err("already a member"));
    assert_eq!(
        act(&mut store, BOB, 103).create_community(
            "psibase-dev".into(),
            0,
            0,
            "".into(),
            "x".into(),
            "".into()
        ),
        Err("that address is taken")
    );
    assert_eq!(
        act(&mut store, BOB, 103).create_community(
            "No".into(),
            0,
            0,
            "".into(),
            "x".into(),
            "".into()
        ),
        Err("an address is 3 to 24 of a-z, 0-9 and hyphen")
    );
    // An account's communities are one range.
    let second = act(&mut store, BOB, 104)
        .create_community(
            "gardening".into(),
            0,
            120,
            "🌱".into(),
            "Gardening".into(),
            "".into(),
        )
        .unwrap();
    let mine = page(
        &store,
        &keys::members_of(BOB),
        &Slice {
            limit: 10,
            ..Default::default()
        },
    );
    let ids: Vec<u32> = mine
        .rows
        .iter()
        .map(|(key, _)| keys::rest::<u32>(key, &keys::members_of(BOB)).unwrap())
        .collect();
    assert_eq!(ids, [id, second]);
}

#[test]
fn posting_writes_nothing_on_the_chain_thread() {
    let (mut store, id) = forum();
    let main = |store: &Mem| -> Vec<(Vec<u8>, Vec<u8>)> {
        store
            .0
            .iter()
            .filter(|(key, _)| key[1] < keys::table::META as u8)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };
    let before = main(&store);
    let topic = act(&mut store, ALICE, 200)
        .new_topic(id, 1, "Hello".into(), text("first"))
        .unwrap()
        .topic;
    act(&mut store, BOB, 201)
        .reply(id, topic, 1, &[CAROL], text("second"))
        .unwrap();
    act(&mut store, CAROL, 202)
        .like(id, topic, 2, true)
        .unwrap();
    act(&mut store, BOB, 203)
        .edit_post(id, topic, 2, text("second, edited"))
        .unwrap();
    assert_eq!(main(&store), before);
}

#[test]
fn a_reply_counts_orders_and_notifies() {
    let (mut store, id) = forum();
    let first = act(&mut store, ALICE, 200)
        .new_topic(id, 1, "One".into(), text("a"))
        .unwrap()
        .topic;
    let second = act(&mut store, BOB, 210)
        .new_topic(id, 1, "Two".into(), text("b"))
        .unwrap()
        .topic;
    assert_eq!((first, second), (1, 2));
    let latest = |store: &Mem| -> Vec<u32> {
        let prefix = keys::latest_in(id, 1);
        page(
            store,
            &prefix,
            &Slice {
                limit: 10,
                ..Default::default()
            },
        )
        .rows
        .iter()
        .map(|(key, _)| keys::rest::<(u32, u32)>(key, &prefix).unwrap().1)
        .collect()
    };
    assert_eq!(latest(&store), [2, 1]);
    let mut reply = act(&mut store, BOB, 220);
    let outcome = reply
        .reply(
            id,
            first,
            1,
            &[CAROL, MALLORY],
            text("to alice, with @carol"),
        )
        .unwrap();
    assert_eq!((outcome.topic, outcome.post), (1, 2));
    // alice was answered, carol mentioned; mallory is no member and is dropped.
    assert!(reply
        .events
        .iter()
        .any(|e| matches!(e, Event::Noticed(to, _) if to == &vec![ALICE, CAROL])));
    assert_eq!(
        latest(&store),
        [1, 2],
        "the reply moved the topic to the front"
    );
    let all = keys::latest_of(id);
    let of_all: Vec<u32> = page(
        &store,
        &all,
        &Slice {
            limit: 10,
            ..Default::default()
        },
    )
    .rows
    .iter()
    .map(|(key, _)| keys::rest::<(u32, u32)>(key, &all).unwrap().1)
    .collect();
    assert_eq!(of_all, [1, 2]);
    let counters: TopicStats = get(&store, &keys::topic_stats(id, first)).unwrap();
    assert_eq!(
        (
            counters.replies,
            counters.bumped,
            counters.last_poster,
            counters.p1,
            counters.p2
        ),
        (1, 220, 2, 1, 2)
    );
    let post: Post = get(&store, &keys::post(id, first, 2)).unwrap();
    assert_eq!(
        (
            post.author,
            post.reply_to,
            post.mentions.clone(),
            post.body.as_slice()
        ),
        (2, 1, vec![3], &b"to alice, with @carol"[..])
    );
    assert_eq!(
        get::<Notif>(&store, &keys::notif(id, 1, 1)).unwrap().kind,
        notif::REPLY
    );
    assert_eq!(
        get::<Notif>(&store, &keys::notif(id, 3, 1)).unwrap().kind,
        notif::MENTION
    );
    assert_eq!(
        get::<MemberStats>(&store, &keys::member_stats(id, 2))
            .unwrap()
            .posts,
        2
    );
    assert_eq!(get::<Stats>(&store, &keys::stats(id)).unwrap().posts, 3);
    assert!(has(&store, &keys::by_author(id, 2, 220, first, 2)));
    assert_eq!(
        act(&mut store, MALLORY, 230).reply(id, first, 0, &[], text("spam")),
        Err("not a member of this community")
    );
    assert_eq!(
        act(&mut store, BOB, 230).reply(id, first, 9, &[], text("x")),
        Err("no such post to reply to")
    );
}

#[test]
fn a_like_is_a_key_and_three_counters() {
    let (mut store, id) = forum();
    let topic = act(&mut store, ALICE, 200)
        .new_topic(id, 1, "One".into(), text("a"))
        .unwrap()
        .topic;
    let post_before = store.0.get(&keys::post(id, topic, 1)).cloned();
    assert_eq!(
        act(&mut store, ALICE, 201).like(id, topic, 1, true),
        Err("a post is not liked by its author")
    );
    act(&mut store, BOB, 202).like(id, topic, 1, true).unwrap();
    act(&mut store, BOB, 203).like(id, topic, 1, true).unwrap();
    act(&mut store, CAROL, 204)
        .like(id, topic, 1, true)
        .unwrap();
    assert_eq!(
        get::<PostStats>(&store, &keys::post_stats(id, topic, 1)).unwrap(),
        PostStats {
            author: 1,
            likes: 2
        }
    );
    assert_eq!(
        get::<TopicStats>(&store, &keys::topic_stats(id, topic))
            .unwrap()
            .likes,
        2
    );
    let alice: MemberStats = get(&store, &keys::member_stats(id, 1)).unwrap();
    assert_eq!(
        (alice.likes_received, alice.notif_seq),
        (2, 1),
        "told of the first like only"
    );
    let likers = page(
        &store,
        &keys::likes_of(id, topic, 1),
        &Slice {
            limit: 10,
            ..Default::default()
        },
    );
    assert_eq!(
        likers
            .rows
            .iter()
            .map(|(_, value)| value.len())
            .collect::<Vec<_>>(),
        [0, 0]
    );
    act(&mut store, BOB, 205).like(id, topic, 1, false).unwrap();
    act(&mut store, BOB, 206).like(id, topic, 1, false).unwrap();
    assert_eq!(
        get::<PostStats>(&store, &keys::post_stats(id, topic, 1))
            .unwrap()
            .likes,
        1
    );
    assert!(!has(&store, &keys::like(id, topic, 1, 2)));
    assert_eq!(
        store.0.get(&keys::post(id, topic, 1)).cloned(),
        post_before,
        "no like rewrites the post"
    );
}

#[test]
fn notifications_keep_the_last_32() {
    let (mut store, id) = forum();
    let topic = act(&mut store, ALICE, 200)
        .new_topic(id, 1, "One".into(), text("a"))
        .unwrap()
        .topic;
    for n in 0..40 {
        act(&mut store, BOB, 300 + n)
            .reply(id, topic, 1, &[], text("again"))
            .unwrap();
    }
    let kept = page(
        &store,
        &keys::notifs_of(id, 1),
        &Slice {
            limit: 100,
            ..Default::default()
        },
    );
    assert_eq!(kept.rows.len(), 32);
    assert!(
        !has(&store, &keys::notif(id, 1, 8))
            && has(&store, &keys::notif(id, 1, 9))
            && has(&store, &keys::notif(id, 1, 40))
    );
}

#[test]
fn invite_only_members_only_and_links() {
    let mut store = Mem::default();
    let id = act(&mut store, ALICE, 100)
        .create_community(
            "founders".into(),
            policy::MEMBERS_ONLY | policy::INVITE_ONLY,
            0,
            "F".into(),
            "Founders".into(),
            "".into(),
        )
        .unwrap();
    assert_eq!(
        act(&mut store, BOB, 101).join(id),
        Err("this community is invite only")
    );
    act(&mut store, ALICE, 102).invite(id, BOB).unwrap();
    assert_eq!(
        get::<Member>(&store, &keys::member(BOB, id))
            .unwrap()
            .standing,
        standing::INVITED
    );
    assert_eq!(
        act(&mut store, BOB, 103).new_topic(id, 1, "x".into(), text("x")),
        Err("not a member of this community")
    );
    act(&mut store, BOB, 104).accept_invite(id).unwrap();
    assert_eq!(
        get::<Member>(&store, &keys::member(BOB, id)).unwrap(),
        Member {
            member_no: 2,
            role: 0,
            standing: 0,
            until: 0
        }
    );
    // Members do not invite unless the community lets them.
    assert_eq!(
        act(&mut store, BOB, 105).invite(id, CAROL),
        Err("only staff invite to this community")
    );
    // An invitation that ran out is none.
    act(&mut store, ALICE, 106).invite(id, CAROL).unwrap();
    assert_eq!(
        act(&mut store, CAROL, 106 + bound::INVITE_SECONDS).accept_invite(id),
        Err("no invitation waits for you here")
    );
    // A link: two uses.
    act(&mut store, ALICE, 200)
        .create_invite_link(id, 77, 2, 1000)
        .unwrap();
    assert_eq!(
        act(&mut store, MALLORY, 201).join_with_link(id, 78),
        Err("that link is not valid")
    );
    act(&mut store, MALLORY, 202)
        .join_with_link(id, 77)
        .unwrap();
    act(&mut store, CAROL, 203).join_with_link(id, 77).unwrap();
    assert!(!has(&store, &keys::invite_link(id, 77)));
    assert_eq!(get::<Stats>(&store, &keys::stats(id)).unwrap().members, 4);
}

#[test]
fn roles_standing_and_staff_actions() {
    let (mut store, id) = forum();
    act(&mut store, MALLORY, 110).join(id).unwrap();
    assert_eq!(
        act(&mut store, BOB, 120).set_role(id, CAROL, role::MODERATOR),
        Err("admins only")
    );
    act(&mut store, ALICE, 121)
        .set_role(id, BOB, role::MODERATOR)
        .unwrap();
    assert!(has(&store, &keys::staff(id, 2)));
    assert_eq!(
        act(&mut store, ALICE, 122).set_role(id, ALICE, role::MEMBER),
        Err("the owner's role does not change")
    );
    let topic = act(&mut store, MALLORY, 130)
        .new_topic(id, 1, "Buy now".into(), text("spam"))
        .unwrap()
        .topic;
    act(&mut store, CAROL, 131).flag(id, topic, 1, 1).unwrap();
    assert!(has(&store, &keys::flag(id, topic, 1, 3)));
    assert_eq!(
        act(&mut store, CAROL, 132).hide_post(id, topic, 1, true),
        Err("staff only")
    );
    act(&mut store, BOB, 133)
        .hide_post(id, topic, 1, true)
        .unwrap();
    assert_ne!(
        get::<Post>(&store, &keys::post(id, topic, 1))
            .unwrap()
            .flags
            & post_flag::HIDDEN,
        0
    );
    assert!(
        !has(&store, &keys::flag(id, topic, 1, 3)),
        "hiding resolves the flags"
    );
    assert_eq!(
        get::<Notif>(&store, &keys::notif(id, 4, 1)).unwrap().kind,
        notif::MODERATED
    );
    // Silenced: reads, cannot act, until the time passes.
    act(&mut store, BOB, 140).silence(id, MALLORY, 500).unwrap();
    assert_eq!(
        act(&mut store, MALLORY, 141).reply(id, topic, 0, &[], text("more")),
        Err("you are silenced in this community")
    );
    assert!(act(&mut store, MALLORY, 501)
        .reply(id, topic, 0, &[], text("more"))
        .is_ok());
    assert_eq!(
        act(&mut store, BOB, 142).silence(id, ALICE, 500),
        Err("not on staff of equal or higher role")
    );
    // Banned: out, and cannot come back.
    act(&mut store, BOB, 150).ban(id, MALLORY).unwrap();
    assert_eq!(
        act(&mut store, MALLORY, 151).join(id),
        Err("you are banned from this community")
    );
    assert_eq!(
        get::<MemberDir>(&store, &keys::member_dir(id, 4))
            .unwrap()
            .role,
        role::LEFT
    );
    assert_eq!(get::<Stats>(&store, &keys::stats(id)).unwrap().members, 3);
    act(&mut store, BOB, 152).unban(id, MALLORY).unwrap();
    act(&mut store, MALLORY, 153).join(id).unwrap();
    assert_eq!(
        get::<Member>(&store, &keys::member(MALLORY, id))
            .unwrap()
            .member_no,
        5
    );
    // Unlisting takes a topic out of the list; pinning indexes it.
    act(&mut store, BOB, 160)
        .set_topic_flags(id, topic, topic_flag::UNLISTED | topic_flag::PINNED)
        .unwrap();
    assert!(page(
        &store,
        &keys::latest_in(id, 1),
        &Slice {
            limit: 10,
            ..Default::default()
        }
    )
    .rows
    .is_empty());
    assert!(has(&store, &keys::pinned(id, topic)));
    // Ownership.
    assert_eq!(
        act(&mut store, ALICE, 170).leave(id),
        Err("the owner hands the community on before leaving")
    );
    act(&mut store, ALICE, 171)
        .transfer_ownership(id, CAROL)
        .unwrap();
    act(&mut store, ALICE, 172).leave(id).unwrap();
    assert_eq!(
        get::<Community>(&store, &keys::community(id))
            .unwrap()
            .owner,
        CAROL
    );
    let log = page(
        &store,
        &keys::of_community(keys::table::MOD_LOG, 0, id),
        &Slice {
            limit: 100,
            ..Default::default()
        },
    );
    assert!(log.rows.len() >= 6);
}

#[test]
fn categories_edits_and_deletes() {
    let (mut store, id) = forum();
    act(&mut store, ALICE, 110)
        .set_category(
            id,
            2,
            30,
            category_flag::STAFF_ONLY,
            "Announcements".into(),
            "".into(),
        )
        .unwrap();
    assert_eq!(
        act(&mut store, BOB, 111).new_topic(id, 2, "x".into(), text("x")),
        Err("only staff start topics in this category")
    );
    let topic = act(&mut store, ALICE, 112)
        .new_topic(id, 2, "News".into(), text("n"))
        .unwrap()
        .topic;
    assert_eq!(
        act(&mut store, ALICE, 113).remove_category(id, 2),
        Err("the category has topics")
    );
    act(&mut store, ALICE, 114)
        .edit_topic(id, topic, "Old news".into(), 1)
        .unwrap();
    assert_eq!(
        get::<CategoryStats>(&store, &keys::category_stats(id, 1))
            .unwrap()
            .topics,
        1
    );
    assert!(
        has(&store, &keys::latest(id, 1, 112, topic))
            && !has(&store, &keys::latest(id, 2, 112, topic))
    );
    act(&mut store, ALICE, 115).remove_category(id, 2).unwrap();
    act(&mut store, BOB, 120)
        .reply(id, topic, 0, &[], text("reply"))
        .unwrap();
    assert_eq!(
        act(&mut store, CAROL, 121).edit_post(id, topic, 2, text("mine now")),
        Err("only its author or staff edit a post")
    );
    act(&mut store, BOB, 122).delete_post(id, topic, 2).unwrap();
    let gone: Post = get(&store, &keys::post(id, topic, 2)).unwrap();
    assert!(gone.body.is_empty() && gone.flags & post_flag::DELETED != 0);
    assert_eq!(
        act(&mut store, BOB, 123).edit_post(id, topic, 2, text("back")),
        Err("the post was deleted")
    );
    act(&mut store, ALICE, 124)
        .set_topic_flags(id, topic, topic_flag::CLOSED)
        .unwrap();
    assert_eq!(
        act(&mut store, BOB, 125).reply(id, topic, 0, &[], text("late")),
        Err("the topic is closed")
    );
}

#[test]
fn pages_from_either_end() {
    let (mut store, id) = forum();
    for n in 0..5 {
        act(&mut store, ALICE, 200 + n)
            .new_topic(id, 1, format!("t{n}"), text("x"))
            .unwrap();
    }
    let prefix = keys::latest_in(id, 1);
    let ids = |rows: &crate::store::Rows| -> Vec<u32> {
        rows.rows
            .iter()
            .map(|(key, _)| keys::rest::<(u32, u32)>(key, &prefix).unwrap().1)
            .collect()
    };
    let first = page(
        &store,
        &prefix,
        &Slice {
            limit: 2,
            ..Default::default()
        },
    );
    assert_eq!((ids(&first), first.more), (vec![5, 4], true));
    let next = page(
        &store,
        &prefix,
        &Slice {
            after: Some(first.rows[1].0.clone()),
            limit: 2,
            ..Default::default()
        },
    );
    assert_eq!((ids(&next), next.more), (vec![3, 2], true));
    let last = page(
        &store,
        &prefix,
        &Slice {
            limit: 2,
            from_end: true,
            ..Default::default()
        },
    );
    assert_eq!((ids(&last), last.more), (vec![2, 1], true));
    let back = page(
        &store,
        &prefix,
        &Slice {
            before: Some(last.rows[0].0.clone()),
            limit: 10,
            from_end: true,
            ..Default::default()
        },
    );
    assert_eq!((ids(&back), back.more), (vec![5, 4, 3], false));
    let between = page(
        &store,
        &prefix,
        &Slice {
            after: Some(first.rows[0].0.clone()),
            before: Some(last.rows[1].0.clone()),
            limit: 10,
            ..Default::default()
        },
    );
    assert_eq!(ids(&between), [4, 3, 2]);
}
