//! Small groups over the mailbox: three devices.

mod common;
use common::*;

/// Three accounts that have each opened a conversation with the others (nobody is a stranger).
fn three() -> (World, Peer, Peer, Peer) {
    let world = World::new();
    let (alice, bob, carol) = (
        world.member("alice"),
        world.member("bob"),
        world.member("carol"),
    );
    for (peer, others) in [
        (&alice, ["bob", "carol"]),
        (&bob, ["alice", "carol"]),
        (&carol, ["alice", "bob"]),
    ] {
        for other in others {
            peer.open_dm(other);
        }
    }
    (world, alice, bob, carol)
}

fn members(peer: &Peer, conv: &str) -> Vec<String> {
    peer.info(conv)
        .members
        .into_iter()
        .map(|member| member.account)
        .collect()
}

/// The lines of a group that say what was done to it: (who, what, with what).
fn notes(peer: &Peer, conv: &str) -> Vec<(String, String, String)> {
    peer.lines(conv)
        .into_iter()
        .filter(|line| line.kind == "group")
        .map(|line| (line.from, line.note, line.text))
        .collect()
}

fn group(alice: &Peer, name: &str, with: &[&str]) -> String {
    alice.call(
        "create_group",
        (
            name.to_string(),
            with.iter().map(|name| name.to_string()).collect::<Vec<_>>(),
            None::<chat_client_plugin::api::OutPicture>,
        ),
    )
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn a_group_is_created_written_in_by_all_grown_renamed_and_left() {
    let (world, alice, bob, carol) = three();
    let all = [&alice, &bob, &carol];
    let before = alice.transactions();
    let conv = group(&alice, "Hiking", &["bob"]);
    assert_eq!(
        alice.transactions() - before,
        1,
        "a group made: one transaction"
    );
    world.settle(&all);
    for peer in [&alice, &bob] {
        let info = peer.info(&conv);
        assert_eq!(
            (
                info.title.as_str(),
                info.group,
                info.admin.as_deref(),
                info.request,
                info.left
            ),
            ("Hiking", true, Some("alice"), false, false),
            "{}",
            peer.user
        );
        assert_eq!(members(peer, &conv), ["alice", "bob"]);
        assert_eq!(
            notes(peer, &conv),
            [(
                "alice".to_string(),
                "created".to_string(),
                "Hiking".to_string()
            )]
        );
    }
    assert!(
        carol.conv(&conv).is_none(),
        "nothing of it reaches an account that is not in it"
    );

    // A message to the group is ONE transaction, whoever many read it.
    let before = bob.transactions();
    let first = bob.send(&conv, "saturday?");
    assert_eq!(bob.transactions() - before, 1);
    world.settle(&all);
    assert_eq!(alice.texts(&conv), ["saturday?"]);
    assert_eq!(bob.line(&conv, &first).state, "delivered");

    // Any member adds: the new member gets the whole log, and none of what was said before.
    bob.done("add_members", (conv.clone(), names(&["carol"])));
    world.settle(&all);
    for peer in all {
        assert_eq!(
            members(peer, &conv),
            ["alice", "bob", "carol"],
            "{}",
            peer.user
        );
    }
    assert_eq!(
        notes(&carol, &conv),
        [
            (
                "alice".to_string(),
                "created".to_string(),
                "Hiking".to_string()
            ),
            ("bob".to_string(), "added".to_string(), "carol".to_string())
        ]
    );
    assert!(carol.texts(&conv).is_empty());
    assert!(!carol.conv(&conv).unwrap().request);

    let id = carol.send(&conv, "I am in");
    world.settle(&all);
    assert_eq!(alice.texts(&conv), ["saturday?", "I am in"]);
    assert_eq!(bob.texts(&conv), ["saturday?", "I am in"]);
    assert_eq!(
        carol.line(&conv, &id).state,
        "delivered",
        "delivered: every other member's device has it"
    );
    // Reading says nothing by itself: a member's receipt goes with that member's next word in the group.
    alice.mark_read(&conv);
    bob.mark_read(&conv);
    world.settle(&all);
    assert_eq!(carol.line(&conv, &id).state, "delivered");
    alice.react(&conv, &id, "+1", true);
    world.settle(&all);
    assert_eq!(
        carol.line(&conv, &id).state,
        "delivered",
        "read: not before every member read it"
    );
    bob.react(&conv, &id, "+1", true);
    world.settle(&all);
    assert_eq!(carol.line(&conv, &id).state, "read");

    // Any member renames.
    carol.done("rename_group", (conv.clone(), "Hiking club".to_string()));
    world.settle(&all);
    for peer in all {
        assert_eq!(
            peer.conv(&conv).unwrap().title,
            "Hiking club",
            "{}",
            peer.user
        );
    }
    assert_eq!(
        notes(&alice, &conv).last().unwrap(),
        &(
            "carol".to_string(),
            "renamed".to_string(),
            "Hiking club".to_string()
        )
    );

    // A member leaves: it reads nothing more and can say nothing more.
    bob.done("leave_group", (conv.clone(),));
    world.settle(&all);
    assert_eq!(members(&alice, &conv), ["alice", "carol"]);
    assert_eq!(members(&carol, &conv), ["alice", "carol"]);
    assert!(bob.info(&conv).left);
    assert!(bob.try_send(&conv, "wait").is_err());
    alice.send(&conv, "just us");
    world.settle(&all);
    assert_eq!(carol.texts(&conv).last().unwrap(), "just us");
    assert_eq!(bob.texts(&conv), ["saturday?", "I am in"]);
    assert_eq!(
        notes(&carol, &conv).last().unwrap(),
        &("bob".to_string(), "left".to_string(), String::new())
    );
    assert!(
        world.chain(|chain| chain.mails.is_empty() && chain.refused.is_empty()),
        "{:?}",
        world.chain(|chain| chain.refused.clone())
    );

    // All of it is there after a restart.
    let (lines, info) = (carol.lines(&conv), carol.info(&conv));
    let carol = world.restart(carol);
    assert_eq!(carol.lines(&conv), lines);
    assert_eq!(carol.info(&conv), info);
}

#[test]
fn only_the_admin_removes_and_a_removed_member_reads_nothing_more_and_is_not_heard() {
    let (world, alice, bob, carol) = three();
    let all = [&alice, &bob, &carol];
    let conv = group(&alice, "Board", &["bob", "carol"]);
    world.settle(&all);
    alice.send(&conv, "welcome");
    world.settle(&all);
    assert_eq!(carol.texts(&conv), ["welcome"]);

    let refused = bob
        .try_done("remove_members", (conv.clone(), names(&["carol"])))
        .unwrap_err();
    assert!(refused.contains("admin"), "{refused}");

    alice.done("remove_members", (conv.clone(), names(&["carol"])));
    // Carol's device has not heard yet, and she writes: the others' devices do not show it.
    let late = carol.send(&conv, "about the budget");
    world.settle(&[&alice, &bob]);
    assert_eq!(alice.texts(&conv), ["welcome"]);
    assert_eq!(bob.texts(&conv), ["welcome"]);
    assert_eq!(members(&bob, &conv), ["alice", "bob"]);

    // What is said after it has no slot for her: there is nothing for her to open.
    let secret = alice.send(&conv, "now that she is gone");
    let mail = world.chain(|chain| chain.mails.values().last().unwrap().to.clone());
    assert_eq!(
        mail,
        [account("bob")],
        "the mail is addressed to the members only"
    );
    world.settle(&all);
    assert_eq!(bob.texts(&conv), ["welcome", "now that she is gone"]);
    assert_eq!(carol.texts(&conv), ["welcome", "about the budget"]);
    assert!(carol.info(&conv).left);
    assert_eq!(
        notes(&carol, &conv).last().unwrap(),
        &(
            "alice".to_string(),
            "removed".to_string(),
            "carol".to_string()
        )
    );
    assert!(carol.try_send(&conv, "hello?").is_err());
    assert_eq!(
        carol.line(&conv, &late).state,
        "sent",
        "nobody says they got it"
    );
    assert_eq!(alice.line(&conv, &secret).state, "delivered");
    // Even handed the sealed bytes (a node that sends her the mail's body), her device finds no slot in it.
    let body = world.chain(|chain| {
        chain
            .events
            .iter()
            .rev()
            .find_map(|(readers, body)| {
                (readers.as_deref() == Some(&[account("bob")][..])).then(|| body.clone())
            })
            .unwrap()
    });
    world.chain(|chain| chain.events.push((Some(vec![account("carol")]), body)));
    world.settle(&all);
    assert_eq!(carol.texts(&conv), ["welcome", "about the budget"]);
    // And what she wrote is still not shown by the others, now or after a restart.
    let bob = world.restart(bob);
    world.settle(&[&alice, &bob, &carol]);
    assert_eq!(bob.texts(&conv), ["welcome", "now that she is gone"]);
}

#[test]
fn a_message_that_comes_before_its_groups_operations_is_held_and_shown_when_they_arrive() {
    let (world, alice, bob, _carol) = three();
    let conv = group(&alice, "Early", &["bob"]);
    alice.send(&conv, "first!");
    // Bob's device is sent the message BEFORE the mail that makes the group.
    bob.on(|host| {
        host.delay_mails = 1;
        assert!(host.pump());
    });
    assert_eq!(bob.texts(&conv), ["first!"]);
    assert_eq!(bob.info(&conv).title, "Early");
    world.settle(&[&alice, &bob]);
    assert!(world.chain(|chain| chain.mails.is_empty()));

    // And across a restart: the message alone, the device off, then the operations.
    let other = group(&alice, "Later", &["bob"]);
    // (The node is slow with the mail that makes the group: neither its event nor its row is there yet.)
    let made = world.chain(|chain| (chain.events.len() - 1, chain.last));
    alice.send(&other, "are you there");
    let withheld = world.chain(|chain| {
        (
            chain.events.remove(made.0),
            chain.mails.remove(&made.1).unwrap(),
        )
    });
    world.settle(&[&bob]);
    assert!(bob.conv(&other).is_none(), "held: no group, no line");
    let bob = world.restart(bob);
    assert!(bob.conv(&other).is_none());
    world.chain(|chain| {
        chain.events.push(withheld.0);
        chain.mails.insert(made.1, withheld.1);
    });
    world.settle(&[&bob, &alice]);
    assert_eq!(bob.texts(&other), ["are you there"]);
}

#[test]
fn a_group_made_by_a_stranger_is_a_request() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = group(&alice, "Winners", &["bob"]);
    alice.send(&conv, "you won");
    let before = bob.transactions();
    world.settle(&[&alice, &bob]);
    assert!(bob.conv(&conv).unwrap().request);
    assert_eq!(bob.applied()[before..], [vec!["ack"]]);
    bob.done("decline_request", (conv.clone(),));
    alice.send(&conv, "claim now");
    world.settle(&[&alice, &bob]);
    assert!(bob.convs().is_empty());
}

#[test]
fn nobody_is_put_in_a_group_without_a_chat_key_and_a_group_holds_at_most_32() {
    let (_world, alice, _bob, _carol) = three();
    let refused = alice
        .try_call::<_, String>(
            "create_group",
            (
                "Ghosts".to_string(),
                names(&["bob", "dave"]),
                None::<chat_client_plugin::api::OutPicture>,
            ),
        )
        .unwrap_err();
    assert!(refused.contains("no chat key"), "{refused}");
    assert!(alice.convs().iter().all(|line| !line.group));
    assert!(alice
        .try_call::<_, String>(
            "create_group",
            (
                String::new(),
                names(&["bob"]),
                None::<chat_client_plugin::api::OutPicture>
            )
        )
        .is_err());
    let many: Vec<String> = (0..32).map(|at| format!("member{at}")).collect();
    assert!(alice
        .try_call::<_, String>(
            "create_group",
            (
                "Crowd".to_string(),
                many,
                None::<chat_client_plugin::api::OutPicture>
            )
        )
        .unwrap_err()
        .contains("32"));
}
