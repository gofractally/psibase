//! Messages of two accounts over the chain's mailbox.

mod common;
use common::*;

fn two() -> (World, Peer, Peer, String) {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    // Each has opened the conversation: neither is a stranger to the other.
    let conv = alice.open_dm("bob");
    assert_eq!(
        bob.open_dm("alice"),
        conv,
        "both sides derive the same conversation"
    );
    (world, alice, bob, conv)
}

#[test]
fn a_text_arrives_is_acked_in_one_transaction_and_the_receipts_move_the_senders_line_to_read() {
    let (world, alice, bob, conv) = two();
    let before = (alice.transactions(), bob.transactions());

    // Stored at once, while its transaction is on its way.
    let call = alice.send_held(&conv, "hello bob");
    let line = &alice.lines(&conv)[0];
    assert_eq!(
        (line.text.as_str(), line.state.as_str(), line.mine),
        ("hello bob", "sending", true)
    );
    let id = alice.release(call).unwrap();
    assert_eq!(id, line.id);
    assert_eq!(id.len(), 32, "an id is 16 bytes in hex");
    assert_eq!(alice.line(&conv, &id).state, "sent");
    assert_eq!(
        alice.transactions() - before.0,
        1,
        "a message sent is one transaction"
    );
    assert_eq!(world.chain(|chain| chain.inbox("bob").len()), 1);

    // Bob's device hears of it, shows it, and its page acknowledges it and says "delivered" in ONE transaction.
    world.settle(&[&bob]);
    let got = &bob.lines(&conv)[0];
    assert_eq!(
        (
            got.text.as_str(),
            got.from.as_str(),
            got.mine,
            got.id.as_str()
        ),
        ("hello bob", "alice", false, id.as_str())
    );
    let line = bob.conv(&conv).unwrap();
    assert_eq!(
        (line.unread, line.last_text.as_str(), line.request),
        (1, "hello bob", false)
    );
    assert_eq!(bob.applied()[before.1..], [vec!["ack", "send"]]);
    assert!(
        world.chain(|chain| chain.inbox("bob").is_empty()),
        "the mail is gone from the chain"
    );
    assert!(bob.heard("sync_wanted") > 0 && bob.heard("changed") > 0);

    // Alice's device hears the receipt, and acknowledges that mail: one more of hers.
    world.settle(&[&alice]);
    assert_eq!(alice.line(&conv, &id).state, "delivered");
    assert_eq!(alice.applied()[before.0..], [vec!["send"], vec!["ack"]]);

    // Bob reads: on his device only. No transaction, nothing owed that a page's `sync` would make one of.
    let wanted = bob.heard("sync_wanted");
    bob.mark_read(&conv);
    assert_eq!(bob.conv(&conv).unwrap().unread, 0);
    assert_eq!(bob.status().pending, 0);
    world.settle(&[&alice, &bob]);
    assert_eq!(bob.heard("sync_wanted"), wanted);
    assert_eq!(
        bob.applied()[before.1..],
        [vec!["ack", "send"]],
        "reading made no transaction"
    );
    assert_eq!(alice.line(&conv, &id).state, "delivered");
    assert_eq!(alice.applied().len() - before.0, 2);

    // Bob answers: the receipt rides in his message's transaction; no receipt answers a receipt.
    bob.send(&conv, "hello alice");
    assert_eq!(
        bob.applied()[before.1..],
        [vec!["ack", "send"], vec!["send", "send"]]
    );
    world.settle(&[&alice, &bob]);
    assert_eq!(alice.line(&conv, &id).state, "read");
    assert_eq!(
        bob.applied().len() - before.1,
        3,
        "bob acknowledges alice's receipt for his message, and nothing else"
    );
    assert!(
        world.chain(|chain| chain.mails.is_empty() && chain.refused.is_empty()),
        "{:?}",
        world.chain(|chain| chain.refused.clone())
    );
    assert_eq!(alice.status().pending + bob.status().pending, 0);
}

#[test]
fn a_transaction_the_plugin_starts_by_itself_is_never_asked_of_the_host() {
    let (world, alice, bob, conv) = two();
    alice.send(&conv, "one");
    // Bob's device hears the mail, and no page answers `sync_wanted`.
    assert!(bob.on(|host| host.pump()));
    assert_eq!(bob.texts(&conv), ["one"]);
    assert!(bob.status().pending > 0);
    assert_eq!(
        world.chain(|chain| (chain.refused.len(), chain.inbox("bob").len())),
        (0, 1),
        "nothing was asked that a host refuses"
    );
    // A command of the page IN THE MOMENT THE MAIL CAME takes the receipt with it and leaves the acknowledgement:
    // a node refuses an `ack` pushed that soon after it told of the mail ("no such mail"), and the message with it.
    bob.send(&conv, "two");
    assert_eq!(bob.applied().last().unwrap(), &["send", "send"]);
    assert!(bob.status().pending > 0);
    assert_eq!(world.chain(|chain| chain.refused.len()), 0);
    // A moment later any command takes the work with it.
    bob.on(|host| host.wait(chat_client_plugin::engine::ACK_SETTLE_MS));
    bob.send(&conv, "three");
    assert_eq!(bob.applied().last().unwrap(), &["ack", "send"]);
    assert_eq!(bob.status().pending, 0);
}

#[test]
fn several_mails_that_came_together_cost_the_receiver_one_transaction() {
    let (world, alice, bob, conv) = two();
    for text in ["one", "two", "three"] {
        alice.send(&conv, text);
    }
    let before = bob.transactions();
    world.settle(&[&bob]);
    assert_eq!(bob.texts(&conv), ["one", "two", "three"]);
    assert_eq!(
        bob.applied()[before..],
        [vec!["ack", "send"]],
        "three mails acknowledged and one receipt for the three"
    );
    world.settle(&[&alice]);
    assert!(alice
        .lines(&conv)
        .iter()
        .all(|line| line.state == "delivered"));
}

#[test]
fn a_receiver_that_was_off_gets_the_message_when_it_starts() {
    let (world, alice, bob, conv) = two();
    let kept = bob.stop();
    alice.send(&conv, "while you were out");
    let bob = Peer::start(&world.chain, "bob", kept);
    let locked = bob
        .try_call::<_, Connection>("conversations", (psibase_client_plugin::Page::first(5),))
        .unwrap_err();
    assert!(
        locked.contains("locked"),
        "locked, nothing is answered: {locked}"
    );
    bob.unlock();
    world.settle(&[&bob, &alice]);
    assert_eq!(bob.texts(&conv), ["while you were out"]);
    assert!(world.chain(|chain| chain.mails.is_empty()));
    assert_eq!(alice.lines(&conv)[0].state, "delivered");
}

type Connection = psibase_client_plugin::Connection<ConvLine>;

#[test]
fn an_inbox_of_sixty_mails_is_read_in_pages_at_start_and_acknowledged_in_one_transaction() {
    let (world, alice, bob, conv) = two();
    let kept = bob.stop();
    for at in 0..60 {
        alice.send(&conv, &format!("message {at}"));
    }
    let before = world.chain(|chain| (chain.applied_by("bob").len(), chain.queries.len()));
    let bob = Peer::start(&world.chain, "bob", kept);
    bob.unlock();
    world.settle(&[&bob]);
    let texts = bob.texts(&conv);
    assert_eq!(texts.len(), 60);
    assert_eq!(
        (texts[0].as_str(), texts[59].as_str()),
        ("message 0", "message 59")
    );
    let pages = world.chain(|chain| {
        chain.queries[before.1..]
            .iter()
            .filter(|(user, query)| user == "bob" && query.contains("inbox("))
            .map(|(_, query)| query.contains("after:"))
            .collect::<Vec<_>>()
    });
    assert_eq!(pages, [false, true], "50 and then the 10 after them");
    assert_eq!(
        bob.applied()[before.0..],
        [vec!["ack", "send"]],
        "60 mails: one `ack` and one receipt"
    );
    world.settle(&[&alice]);
    assert!(alice
        .lines(&conv)
        .iter()
        .all(|line| line.state == "delivered"));
    assert_eq!(bob.conv(&conv).unwrap().unread, 60);
}

#[test]
fn the_same_mail_again_is_dropped_and_a_changed_body_is_refused_and_both_are_acknowledged() {
    let (world, alice, bob, conv) = two();
    alice.send(&conv, "only once");
    let body = world.chain(|chain| chain.mails.values().next().unwrap().body.clone());
    world.settle(&[&bob, &alice]);
    // The node (or anybody who saw the transaction) sends the same bytes again, in alice's name.
    world.chain(|chain| {
        chain
            .send(account("alice"), vec![account("bob")], body.clone())
            .unwrap()
    });
    // And with one bit of the sealed part changed.
    for at in [body.len() - 1, body.len() / 2, 40] {
        let mut changed = body.clone();
        changed[at] ^= 1;
        world.chain(|chain| {
            chain
                .send(account("alice"), vec![account("bob")], changed)
                .unwrap()
        });
    }
    // And bytes that are no envelope at all.
    world.chain(|chain| {
        chain
            .send(account("alice"), vec![account("bob")], vec![1, 2, 3])
            .unwrap()
    });
    world.settle(&[&bob, &alice]);
    assert_eq!(bob.texts(&conv), ["only once"]);
    assert_eq!(bob.conv(&conv).unwrap().unread, 1);
    assert!(
        world.chain(|chain| chain.mails.is_empty()),
        "what is refused is acknowledged too: it would come again for ever"
    );
    // The same body in a third account's name: its signature is not that account's.
    let carol = world.member("carol");
    world.chain(|chain| {
        chain
            .send(account("carol"), vec![account("bob")], body)
            .unwrap()
    });
    world.settle(&[&bob, &carol]);
    assert_eq!(bob.convs().len(), 1);
    assert!(world.chain(|chain| chain.mails.is_empty()));
}

#[test]
fn a_reply_shows_what_it_answers_and_a_reaction_is_put_and_taken_back() {
    let (world, alice, bob, conv) = two();
    let first = alice.send(&conv, "shall we meet at noon?");
    world.settle(&[&bob, &alice]);
    let reply = bob.send_with(&conv, "yes", Some(first.clone()), Vec::new());
    bob.react(&conv, &first, "+1", true);
    world.settle(&[&bob, &alice]);
    let line = alice.line(&conv, &reply);
    assert_eq!(line.reply_to.as_deref(), Some(first.as_str()));
    assert_eq!(
        line.reply_preview.as_deref(),
        Some("shall we meet at noon?")
    );
    for peer in [&alice, &bob] {
        let reactions = peer.line(&conv, &first).reactions;
        assert_eq!(reactions.len(), 1, "{}", peer.user);
        assert_eq!(
            (reactions[0].emoji.as_str(), &reactions[0].by),
            ("+1", &vec!["bob".to_string()])
        );
    }
    alice.react(&conv, &first, "+1", true);
    world.settle(&[&bob, &alice]);
    assert_eq!(
        bob.line(&conv, &first).reactions[0].by,
        ["alice", "bob"],
        "by name: one order on every device, whichever heard of which first"
    );
    assert_eq!(alice.line(&conv, &first).reactions[0].by, ["alice", "bob"]);
    bob.react(&conv, &first, "+1", false);
    world.settle(&[&bob, &alice]);
    assert_eq!(alice.line(&conv, &first).reactions[0].by, ["alice"]);
    alice.react(&conv, &first, "+1", false);
    world.settle(&[&bob, &alice]);
    assert!(
        bob.line(&conv, &first).reactions.is_empty()
            && alice.line(&conv, &first).reactions.is_empty()
    );
    assert_eq!(
        bob.conv(&conv).unwrap().unread,
        1,
        "a reaction is not an unread message"
    );
}

#[test]
fn a_message_deleted_for_me_is_gone_here_only_and_stays_gone() {
    let (world, alice, bob, conv) = two();
    let (one, _two) = (alice.send(&conv, "one"), alice.send(&conv, "two"));
    world.settle(&[&bob, &alice]);
    bob.done("delete_for_me", (conv.clone(), one.clone()));
    assert_eq!(bob.texts(&conv), ["two"]);
    assert_eq!(alice.texts(&conv), ["one", "two"]);
    let bob = world.restart(bob);
    assert_eq!(bob.texts(&conv), ["two"]);
    // The same bytes again do not bring it back.
    assert!(bob
        .try_done("delete_for_me", (conv.clone(), "00".repeat(16)))
        .is_err());
}

#[test]
fn what_is_too_large_for_the_mailbox_waits_and_no_transaction_is_made() {
    let (world, alice, bob, conv) = two();
    let before = alice.transactions();
    let photo = OutAttachment {
        name: "photo.jpg".to_string(),
        mime: "image/jpeg".to_string(),
        bytes: (0..20_000u32).map(|at| (at * 31 % 251) as u8).collect(),
    };
    let id = alice.send_with(&conv, "look", None, vec![photo.clone()]);
    let line = alice.line(&conv, &id);
    assert_eq!(line.state, "waiting");
    assert!(line.note.contains("direct"), "{}", line.note);
    assert_eq!(
        (
            line.attachments.len(),
            line.attachments[0].size,
            line.attachments[0].name.as_str()
        ),
        (1, 20_000, "photo.jpg")
    );
    assert_eq!(
        alice.call::<_, Vec<u8>>("attachment", (conv.clone(), id.clone(), 0u32)),
        photo.bytes
    );
    assert!(alice.conv(&conv).unwrap().waiting);
    assert_eq!(alice.transactions(), before);
    world.settle(&[&bob, &alice]);
    assert!(bob.lines(&conv).is_empty());
    // It still waits after the device was off.
    let alice = world.restart(alice);
    assert_eq!(alice.line(&conv, &id).state, "waiting");
    // A small one goes through the mailbox, bytes and all.
    let note = OutAttachment {
        name: "note.txt".to_string(),
        mime: "text/plain".to_string(),
        bytes: b"the note".to_vec(),
    };
    let small = alice.send_with(&conv, "", None, vec![note]);
    assert_eq!(alice.line(&conv, &small).state, "sent");
    world.settle(&[&bob, &alice]);
    assert_eq!(
        bob.call::<_, Vec<u8>>("attachment", (conv.clone(), small.clone(), 0u32)),
        b"the note"
    );
    assert_eq!(bob.line(&conv, &small).attachments[0].mime, "text/plain");
}

#[test]
fn a_transaction_the_chain_refuses_fails_the_message_and_retry_sends_it() {
    let (world, alice, bob, conv) = two();
    world.chain(|chain| chain.refuse_next = Some("out of resources".to_string()));
    let id = alice.send(&conv, "hello");
    let line = alice.line(&conv, &id);
    assert_eq!(line.state, "failed");
    assert!(line.note.contains("out of resources"), "{}", line.note);
    alice.done("retry", (conv.clone(), id.clone()));
    assert_eq!(alice.line(&conv, &id).state, "sent");
    world.settle(&[&bob, &alice]);
    assert_eq!(bob.texts(&conv), ["hello"]);
    assert_eq!(alice.line(&conv, &id).state, "delivered");
}

#[test]
fn an_acknowledgement_the_chain_refuses_while_the_mail_is_still_there_stays_owed_and_is_made_again()
{
    // (Seen on a node: the acknowledgement pushed in the moment its mail arrived came back not applied; the mail
    // then stayed in the chain's inbox until the device was started again.)
    // (A first message from a stranger: no receipt is owed, so the transaction is the acknowledgement alone.)
    let (world, _alice, bob, _conv) = two();
    let carol = world.member("carol");
    let conv = carol.open_dm("bob");
    carol.send(&conv, "hello");
    world.chain(|chain| chain.refuse_next = Some("no such mail".to_string()));
    bob.on(|host| {
        host.pump();
        host.page();
    });
    assert_eq!(bob.texts(&conv), ["hello"]);
    assert_eq!(
        world.chain(|chain| chain.inbox("bob")).len(),
        1,
        "the refused acknowledgement left the mail"
    );
    assert!(
        bob.status().pending > 0,
        "the acknowledgement is still owed"
    );
    // The view is asked to sync again, and that one is applied: the row goes.
    world.settle(&[&bob, &carol]);
    assert!(world.chain(|chain| chain.inbox("bob")).is_empty());
    assert_eq!(bob.status().pending, 0);
}

#[test]
fn a_name_that_is_no_account_cannot_be_written_to() {
    let world = World::new();
    let alice = world.member("alice");
    let error = alice
        .try_call::<_, String>("open_dm", ("dave".to_string(),))
        .unwrap_err();
    assert_eq!(error, "there is no account named dave");
    assert!(alice
        .try_call::<_, String>("open_dm", ("Not A Name".to_string(),))
        .is_err());
    assert!(alice.convs().is_empty());
}

/// What bob's account sent to alice that was a read receipt naming `id`, as alice's device took it:
/// her line's state is `read`.
fn read_by_bob(alice: &Peer, conv: &str, id: &str) -> bool {
    alice.line(conv, id).state == "read"
}

#[test]
fn reading_sends_nothing_and_the_receipts_ride_once_in_the_next_message_of_that_conversation() {
    let world = World::new();
    let (alice, bob, carol) = (
        world.member("alice"),
        world.member("bob"),
        world.member("carol"),
    );
    let conv = alice.open_dm("bob");
    assert_eq!(bob.open_dm("alice"), conv);
    let other = bob.open_dm("carol");
    assert_eq!(carol.open_dm("bob"), other);
    let all = [&alice, &bob, &carol];

    let one = alice.send(&conv, "one");
    let two = alice.send(&conv, "two");
    world.settle(&all);
    assert_eq!(alice.line(&conv, &two).state, "delivered");
    let before = bob.transactions();

    // OPENING THE CONVERSATION (what a page does for an address): read here, and nothing leaves the device,
    // however often it is opened and however long a page answers `sync_wanted`.
    bob.mark_read(&conv);
    bob.mark_read(&conv);
    assert_eq!(bob.conv(&conv).unwrap().unread, 0);
    bob.wait(chat_client_plugin::engine::ACK_SETTLE_MS + chat_client_plugin::engine::DEBOUNCE_MS);
    bob.done("sync", ());
    world.settle(&all);
    assert_eq!(bob.transactions(), before, "reading is no transaction");
    assert_eq!(bob.status().pending, 0);
    assert!(!read_by_bob(&alice, &conv, &one) && !read_by_bob(&alice, &conv, &two));

    // A message in ANOTHER conversation does not carry them.
    bob.send(&other, "hello carol");
    assert_eq!(bob.applied()[before..], [vec!["send"]]);
    world.settle(&all);
    assert!(!read_by_bob(&alice, &conv, &two));
    let before = bob.transactions();

    // They are kept while the device is off.
    let bob = world.restart(bob);
    let all = [&alice, &bob, &carol];
    assert_eq!(bob.status().pending, 0);

    // HIS NEXT MESSAGE THERE carries them: one receipt for both, in the message's own transaction.
    bob.send(&conv, "three");
    assert_eq!(bob.applied()[before..], [vec!["send", "send"]]);
    world.settle(&all);
    assert!(read_by_bob(&alice, &conv, &one) && read_by_bob(&alice, &conv, &two));
    let before = bob.transactions();

    // ONCE: reading again and writing again sends the message alone.
    bob.mark_read(&conv);
    bob.send(&conv, "four");
    assert_eq!(bob.applied()[before..], [vec!["send"]]);
    let bob = world.restart(bob);
    bob.send(&conv, "five");
    assert_eq!(bob.applied()[before..], [vec!["send"], vec!["send"]]);
}
