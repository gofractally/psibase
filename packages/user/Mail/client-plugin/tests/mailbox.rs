//! Mail by the mailbox between accounts whose keys come from their
//! published roots, with the vault played by the same derivation.

mod common;
use common::*;
use mail_client_plugin::api::{folder, keys, mark, person, state, RuleView, Settings, Space};

fn has(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
}

#[test]
fn a_message_is_sealed_sent_in_one_transaction_and_read_and_answered_in_its_thread() {
    let chain = chain(&["alice", "bob"], &[]);
    let (alice, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    let status = open(&alice);
    assert!(status.open && status.keys == keys::READY && status.device.len() == 32);
    open(&bob);

    let sent = send(&alice, mail(&["bob"], "Lunch on Friday", "Are you free at noon? The usual place."));
    assert_eq!((sent.state.as_str(), sent.transactions, sent.refused.len(), sent.waiting.len()), (state::SENT, 1, 0, 0));
    {
        let chain = chain.lock().unwrap();
        assert_eq!(chain.applied_by("alice"), vec![vec!["send".to_string()]]);
        let kept = chain.mails.values().next().unwrap();
        assert_eq!(kept.to, vec!["bob".to_string()]);
        // What the network keeps says who it is from and for, and nothing of what it says.
        assert!(!has(&kept.body, "Lunch") && !has(&kept.body, "noon") && !has(&kept.body, "usual"));
    }
    // The sender has it under Sent at once, and not in the inbox.
    assert_eq!(threads(&alice, folder::SENT, "").len(), 1);
    assert!(threads(&alice, folder::INBOX, "").is_empty());

    assert_eq!(sync(&bob), 1);
    assert_eq!(sync(&bob), 0, "a pointer that was dealt with is not fetched again");
    let lines = threads(&bob, folder::INBOX, "");
    assert_eq!(lines.len(), 1);
    assert_eq!((lines[0].subject.as_str(), lines[0].unread, lines[0].count, lines[0].face.as_str()), ("Lunch on Friday", true, 1, "alice"));
    assert!(lines[0].snippet.starts_with("Are you free"));
    assert_eq!(folder(&bob, folder::INBOX).unread, 1);
    assert_eq!(bob.on(|host| host.heard("arrived")), 1);

    let view = thread(&bob, &lines[0].thread);
    assert_eq!(view.messages.len(), 1);
    let message = &view.messages[0];
    assert_eq!((message.from.as_str(), message.body.as_str(), message.mine, message.read), ("alice", "Are you free at noon? The usual place.", false, false));
    mark(&bob, &[&message.id], mark::READ, false);
    assert_eq!(folder(&bob, folder::INBOX).unread, 0);
    assert!(thread(&bob, &lines[0].thread).messages[0].read);

    // An answer: to the sender, quoted, in the same thread on both sides.
    let mut answer: Compose = bob.call("answer", (message.id.clone(), "reply".to_string())).unwrap();
    assert_eq!((answer.to.clone(), answer.subject.as_str()), (vec!["alice".to_string()], "Re: Lunch on Friday"));
    assert!(answer.body.contains("> Are you free at noon?"));
    answer.body = format!("Yes, noon works.{}", answer.body);
    let replied = send(&bob, answer);
    assert_eq!(replied.thread, lines[0].thread);
    assert_eq!(sync(&alice), 1);
    let inbox = threads(&alice, folder::INBOX, "");
    assert_eq!((inbox.len(), inbox[0].count, inbox[0].thread.as_str()), (1, 2, lines[0].thread.as_str()));
    assert_eq!(inbox[0].people, vec!["me".to_string(), "bob".to_string()]);
    assert!(inbox[0].snippet.starts_with("Yes, noon works."), "the snippet is what was written, not what was quoted: {}", inbox[0].snippet);
    let both = thread(&alice, &inbox[0].thread);
    assert_eq!(both.messages.iter().map(|m| m.mine).collect::<Vec<_>>(), vec![true, false]);
    // Reading costs no transaction.
    assert_eq!(chain.lock().unwrap().applied.len(), 2);
}

#[test]
fn nothing_is_sealed_to_an_account_with_no_roots_it_gets_a_knock_and_the_mail_waits() {
    let chain = chain(&["alice", "bob"], &["carol"]);
    let (alice, bob, carol) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"), Peer::start(&chain, "carol"));
    open(&alice);
    open(&bob);
    // The account that has no roots opens nothing, and nothing is made up for it.
    let status = open(&carol);
    assert!(!status.open && status.keys == keys::NO_ROOTS);
    assert_eq!(carol.on(|host| host.decaps + host.signs), 0);
    assert!(carol.on(|host| host.secrets.is_empty()));
    // The device store's key is the vault's secret for this app under one context, and nothing else is asked for.
    assert_eq!(alice.on(|host| host.secrets.clone()), vec![b"mail/store/1".to_vec()]);

    let sent = send(&alice, mail(&["bob", "carol"], "Plans", "The secret plan."));
    assert_eq!((sent.state.as_str(), sent.waiting.clone(), sent.transactions), (state::WAITING, vec!["carol".to_string()], 1));
    assert!(sent.note.contains("carol"));
    {
        let chain = chain.lock().unwrap();
        assert_eq!(chain.applied_by("alice"), vec![vec!["send".to_string(), "knock".to_string()]]);
        assert!(chain.inbox("carol").is_empty(), "nothing at all is kept for an account with no keys");
        assert_eq!(chain.mails.values().next().unwrap().to, vec!["bob".to_string()]);
        assert!(chain.knocks.contains(&("carol".to_string(), "alice".to_string())));
    }
    assert_eq!(sync(&bob), 1);
    assert_eq!(open(&alice).waiting, 1);
    assert!(threads(&alice, folder::SENT, "")[0].trouble);
    // Still no roots: reading the mailbox sends nothing.
    sync(&alice);
    assert_eq!(chain.lock().unwrap().applied.len(), 1);

    // Carol's roots are published (the dock does it after sign-in): the mail goes, to her alone.
    chain.lock().unwrap().roots.insert("carol".to_string(), (1, 0));
    sync(&alice);
    assert_eq!(chain.lock().unwrap().applied_by("alice")[1], vec!["send".to_string()]);
    assert_eq!(open(&alice).waiting, 0);
    assert_eq!(thread(&alice, &sent.thread).messages[0].state, state::SENT);
    let status = open(&carol);
    assert!(status.open && status.unread == 1);
    let line = &threads(&carol, folder::INBOX, "")[0];
    assert_eq!(thread(&carol, &line.thread).messages[0].body, "The secret plan.");
    // She is named in it, so she sees who else it went to.
    assert_eq!(thread(&carol, &line.thread).messages[0].to, vec!["bob".to_string(), "carol".to_string()]);
    // The knock is shown until she has seen it: one transaction.
    assert_eq!(carol.call::<_, Vec<String>>("knocks", ()).unwrap(), vec!["alice".to_string()]);
    carol.call::<_, ()>("knock_seen", (vec!["alice".to_string()],)).unwrap();
    assert!(chain.lock().unwrap().knocks.is_empty());
    assert!(carol.call::<_, Vec<String>>("knocks", ()).unwrap().is_empty());
}

#[test]
fn a_reader_that_is_no_address_no_account_or_of_another_network_stops_the_whole_send() {
    let chain = chain(&["alice", "bob"], &[]);
    let alice = Peer::start(&chain, "alice");
    open(&alice);
    let sent = send(&alice, mail(&["bob", "nobody9", "dave@othernet", "Not A Name!"], "x", "y"));
    assert!(sent.id.is_empty());
    let why: Vec<(&str, &str)> = sent.refused.iter().map(|r| (r.address.as_str(), r.why.as_str())).collect();
    assert!(why.contains(&("dave@othernet", person::OTHER_NETWORK)), "{why:?}");
    assert!(why.iter().any(|(_, why)| *why == person::NOT_AN_ADDRESS), "{why:?}");
    let sent = send(&alice, mail(&["bob", "nobody9"], "x", "y"));
    assert_eq!(sent.refused.iter().map(|r| (r.address.as_str(), r.why.as_str())).collect::<Vec<_>>(), vec![("nobody9", person::NO_ACCOUNT)]);
    assert!(chain.lock().unwrap().applied.is_empty());
    assert!(threads(&alice, folder::SENT, "").is_empty());
    assert!(alice.call::<_, Sent>("send", (mail(&[], "x", "y"),)).unwrap_err().contains("Say who it is for"));
}

#[test]
fn a_blind_copy_is_an_envelope_of_its_own_and_nobody_else_learns_of_it() {
    let chain = chain(&["alice", "bob", "dave"], &[]);
    let (alice, bob, dave) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"), Peer::start(&chain, "dave"));
    open(&alice);
    open(&bob);
    open(&dave);
    let mut message = mail(&["bob"], "Review", "See attached thoughts.");
    message.bcc = vec!["dave".to_string()];
    let sent = send(&alice, message);
    assert_eq!(sent.transactions, 1);
    {
        let chain = chain.lock().unwrap();
        assert_eq!(chain.applied_by("alice"), vec![vec!["send".to_string(), "send".to_string()]]);
        let readers: Vec<Vec<String>> = chain.mails.values().map(|kept| kept.to.clone()).collect();
        assert_eq!(readers, vec![vec!["bob".to_string()], vec!["dave".to_string()]]);
        assert!(!has(&chain.mails[&1].body, "dave"), "the named readers' envelope has no slot for the blind one");
    }
    sync(&bob);
    sync(&dave);
    let at_bob = &thread(&bob, &sent.thread).messages[0];
    assert!(at_bob.bcc.is_empty() && at_bob.to == vec!["bob".to_string()]);
    let at_dave = &thread(&dave, &sent.thread).messages[0];
    assert_eq!((at_dave.body.as_str(), at_dave.to.clone(), at_dave.bcc.len()), ("See attached thoughts.", vec!["bob".to_string()], 0));
    assert_eq!(thread(&alice, &sent.thread).messages[0].bcc, vec!["dave".to_string()]);
}

#[test]
fn what_the_chain_names_is_held_to_its_content_id_its_sender_and_its_signature_and_taken_once() {
    let chain = chain(&["alice", "bob", "mallory"], &[]);
    let (alice, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    open(&alice);
    open(&bob);
    send(&alice, mail(&["bob"], "One", "the only one"));
    {
        let mut chain = chain.lock().unwrap();
        let real = chain.mails[&1].clone();
        // The same envelope under another pointer (a replay), under another sender's name, and bytes that are not the content id's.
        chain.mails.insert(2, Kept { id: 2, ..real.clone() });
        chain.mails.insert(3, Kept { id: 3, from: "mallory".to_string(), ..real.clone() });
        chain.mails.insert(4, Kept { id: 4, ..real.clone() });
        let mut other = real.body.clone();
        *other.last_mut().unwrap() ^= 1;
        chain.lie.insert(4, other.clone());
        // And an envelope whose content was changed, named by its own (right) content id: the signature fails.
        chain.mails.insert(5, Kept { id: 5, cid: psibase_app_keys::sha256(&other).to_vec(), body: other, ..real });
        chain.last = 5;
    }
    assert_eq!(sync(&bob), 1);
    assert_eq!(threads(&bob, folder::ALL, "").len(), 1);
    assert_eq!(thread(&bob, &threads(&bob, folder::INBOX, "")[0].thread).messages.len(), 1);
    assert_eq!(sync(&bob), 0);
}

#[test]
fn the_store_on_the_device_is_sealed_the_same_passkey_opens_it_again_and_another_does_not() {
    let chain = chain(&["alice", "bob"], &[]);
    let (alice, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    open(&alice);
    open(&bob);
    let sent = send(&alice, mail(&["bob"], "Quarterly numbers", "Revenue is up eleven percent."));
    sync(&bob);
    mark(&bob, &[&sent.thread], mark::STAR, true);
    let draft: String = bob.call("save_draft", (mail(&["alice"], "Unfinished thought", "half a sentence"),)).unwrap();
    let store = bob.stop();
    // What the host keeps: nothing of it in the clear, and no row's key says whose it is.
    let mut rows = 0;
    for (table, kept) in &store.tables {
        for (key, value) in kept {
            rows += 1;
            for word in ["Quarterly", "Revenue", "eleven", "Unfinished", "sentence", "alice"] {
                assert!(!has(value, word) && !has(key, word), "{table} keeps {word} in the clear");
            }
        }
    }
    assert!(rows >= 5, "{rows} rows");

    // A second device of the account (nothing kept) reads the mailbox too; the first, restarted, has everything without the chain.
    let second = Peer::start(&chain, "bob");
    assert_eq!(open(&second).unread, 1);
    chain.lock().unwrap().mails.clear();
    let again = Peer::start_with(&chain, "bob", store.clone(), 0);
    let status = open(&again);
    assert!(status.open);
    let lines = threads(&again, folder::STARRED, "");
    assert_eq!((lines.len(), lines[0].subject.as_str()), (1, "Quarterly numbers"));
    assert_eq!(thread(&again, &sent.thread).messages[0].body, "Revenue is up eleven percent.");
    assert_eq!(again.call::<_, Compose>("draft", (draft,)).unwrap().body, "half a sentence");

    // A device whose passkey is not the one the roots were made with: said so, nothing opened, nothing overwritten.
    let other = Peer::start_with(&chain, "bob", store, 1);
    let status = open(&other);
    assert!(!status.open && status.keys == keys::OTHER_PASSKEY);
    assert!(other.call::<_, Sent>("send", (mail(&["alice"], "x", "y"),)).is_err());
}

#[test]
fn stars_labels_the_trash_rules_spam_search_drafts_and_the_two_timers() {
    let chain = chain(&["alice", "bob", "shop"], &[]);
    let (alice, bob, shop) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"), Peer::start(&chain, "shop"));
    open(&alice);
    open(&bob);
    open(&shop);
    bob.on(|host| host.profiles.insert("alice".to_string(), "Alice Liddell".to_string()));

    // A rule made before the mail comes.
    let n: u32 = bob.call("rule_add", (RuleView { n: 0, field: "subject".into(), contains: "invoice".into(), action: "label".into(), label: "Money".into() },)).unwrap();
    assert_eq!(n, 1);
    send(&alice, mail(&["bob"], "Invoice 42", "Please pay by the first."));
    let trip = send(&alice, mail(&["bob"], "Trip photos", "The mountain was wonderful."));
    send(&shop, mail(&["bob"], "SALE SALE SALE", "Everything must go."));
    assert_eq!(sync(&bob), 3);
    assert_eq!(folder(&bob, "label:Money").total, 1);
    assert_eq!(threads(&bob, "label:Money", "")[0].subject, "Invoice 42");
    // (Names come beside the list, never before it: the list is read again when Profiles answered.)
    threads(&bob, folder::INBOX, "");
    assert!(bob.on(|host| host.heard("changed")) > 0);
    assert!(threads(&bob, folder::INBOX, "").iter().any(|line| line.people == vec!["Alice Liddell".to_string()]));

    // Search: words, names from Profiles, operators.
    let subjects = |query: &str| threads(&bob, folder::INBOX, query).into_iter().map(|line| line.subject).collect::<Vec<_>>();
    assert_eq!(subjects("mountain"), vec!["Trip photos"]);
    assert_eq!(subjects("from:shop"), vec!["SALE SALE SALE"]);
    assert_eq!(subjects("liddell invoice"), vec!["Invoice 42"]);
    assert_eq!(subjects("label:money"), vec!["Invoice 42"]);
    assert_eq!(subjects("is:unread").len(), 3);
    assert!(subjects("from:alice has:attachment").is_empty());
    assert!(subjects("after:2099-01-01").is_empty());

    // Spam: the message, and its sender's later mail; not spam: back, and never again.
    let sale = threads(&bob, folder::INBOX, "sale")[0].thread.clone();
    mark(&bob, &[&sale], mark::SPAM, true);
    assert_eq!((threads(&bob, folder::INBOX, "").len(), threads(&bob, folder::SPAM, "").len()), (2, 1));
    send(&shop, mail(&["bob"], "More sale", "Still going."));
    sync(&bob);
    assert_eq!((threads(&bob, folder::INBOX, "").len(), threads(&bob, folder::SPAM, "").len()), (2, 2));
    assert_eq!(bob.on(|host| host.heard("arrived")), 3, "spam does not ring");
    mark(&bob, &[&sale], mark::NOT_SPAM, true);
    send(&shop, mail(&["bob"], "Last sale", "Really."));
    sync(&bob);
    assert_eq!(threads(&bob, folder::INBOX, "").len(), 4);
    assert_eq!(bob.call::<_, u32>("empty", (folder::SPAM.to_string(),)).unwrap(), 1);
    assert!(threads(&bob, folder::SPAM, "").is_empty());
    // Deleted for good is not fetched back from the network.
    bob.on(|host| host.store.tables.remove("Meta"));
    sync(&bob);
    assert!(threads(&bob, folder::SPAM, "").is_empty() && threads(&bob, folder::ALL, "").len() == 4);

    // Stars, the archive, the trash.
    mark(&bob, &[&trip.thread], mark::STAR, true);
    mark(&bob, &[&trip.thread], mark::ARCHIVE, true);
    assert_eq!((threads(&bob, folder::STARRED, "").len(), threads(&bob, folder::INBOX, "").len(), threads(&bob, folder::ALL, "").len()), (1, 3, 4));
    mark(&bob, &[&trip.thread], mark::TRASH, true);
    assert_eq!((threads(&bob, folder::STARRED, "").len(), threads(&bob, folder::TRASH, "").len(), threads(&bob, folder::ALL, "").len()), (0, 1, 3));
    assert_eq!(threads(&bob, folder::INBOX, "in:trash mountain").len(), 1);
    mark(&bob, &[&trip.thread], mark::INBOX, true);
    assert_eq!(threads(&bob, folder::INBOX, "").len(), 4);

    // Labels by hand.
    bob.call::<_, ()>("label_create", ("Travel".to_string(), 200u16)).unwrap();
    bob.call::<_, ()>("label", (vec![trip.thread.clone()], "Travel".to_string(), true, true)).unwrap();
    assert_eq!((folder(&bob, "label:Travel").total, folder(&bob, "label:Travel").hue), (1, 200));
    bob.call::<_, ()>("label_delete", ("Travel".to_string(),)).unwrap();
    assert!(threads(&bob, folder::INBOX, "mountain")[0].labels.is_empty());

    // Drafts.
    let draft: String = bob.call("save_draft", (mail(&["alice", "not finished"], "Re: Trip", "I would lo"),)).unwrap();
    assert_eq!(folder(&bob, folder::DRAFTS).total, 1);
    let mut kept: Compose = bob.call("draft", (draft.clone(),)).unwrap();
    assert_eq!(kept.to, vec!["alice".to_string(), "not finished".to_string()]);
    kept.to = vec!["alice".to_string()];
    kept.body = "I would love to see them.".to_string();
    let sent = send(&bob, kept);
    assert_eq!(sent.state, state::SENT);
    assert_eq!((folder(&bob, folder::DRAFTS).total, folder(&bob, folder::SENT).total), (0, 1));
    let other: String = bob.call("save_draft", (mail(&[], "", "never mind"),)).unwrap();
    bob.call::<_, ()>("discard_draft", (other,)).unwrap();
    assert_eq!(folder(&bob, folder::DRAFTS).total, 0);

    // The receiver's own timer: an hour after reading, on this account's devices only.
    let mut settings: Settings = bob.call("settings", ()).unwrap();
    settings.read_timer_s = 3600;
    bob.call::<_, ()>("set_settings", (settings,)).unwrap();
    let message = thread(&bob, &trip.thread).messages[0].id.clone();
    mark(&bob, &[&message], mark::READ, false);
    assert!(thread(&bob, &trip.thread).messages[0].delete_s > 0);
    bob.on(|host| host.wait(3_599_000));
    sync(&bob);
    assert_eq!(thread(&bob, &trip.thread).messages.len(), 1);
    bob.on(|host| host.wait(2_000));
    sync(&bob);
    assert!(thread(&bob, &trip.thread).messages.is_empty());
    assert_eq!(thread(&alice, &trip.thread).messages.len(), 1, "the sender's copy is the sender's");

    // The sender's date: past it, no copy is kept or shown, anywhere.
    alice.on(|host| host.wait(3_601_000)); // (the same hour passed for her)
    let mut short = mail(&["bob"], "Burn after reading", "This will be gone in an hour.");
    short.ttl_s = 3600;
    let short = send(&alice, short);
    sync(&bob);
    assert_eq!(thread(&bob, &short.thread).messages.len(), 1);
    for peer in [&alice, &bob] {
        peer.on(|host| host.wait(3_601_000));
        sync(peer);
        assert!(thread(peer, &short.thread).messages.is_empty());
    }
}

#[test]
fn only_the_apps_own_view_is_answered() {
    let chain = chain(&["alice", "bob"], &[]);
    let alice = Peer::start(&chain, "alice");
    open(&alice);
    for method in ["status", "open", "folders", "knocks"] {
        let method = method.to_string();
        let refused = alice.on(move |host| host.raw_from("chat", "chat/view", &method, psio::to_pssz(&())));
        assert!(refused.unwrap_err().contains("own view"));
    }
    assert!(alice.on(|host| host.raw_from("mail", "chat", "status", psio::to_pssz(&()))).is_err());
}

#[test]
fn a_file_is_sealed_in_chunks_in_the_senders_files_and_the_message_carries_its_key() {
    let chain = chain(&["alice", "bob"], &[]);
    let (alice, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    open(&alice);
    open(&bob);
    // 2.5 MiB: three chunks, one transaction each.
    let bytes: Vec<u8> = (0..2_621_440u32).map(|n| (n % 251) as u8).collect();
    let marker = b"PLAIN-MARKER-IN-THE-FILE";
    let mut file = bytes.clone();
    file[1000..1000 + marker.len()].copy_from_slice(marker);
    // No grant yet, and nobody answers Files' question: nothing is written, and the words are ChainMail's.
    let waits = alice.call::<_, Attached>("attach", ("report.pdf".to_string(), "application/pdf".to_string(), file.clone())).unwrap_err();
    assert!(waits.starts_with("files-asked: Files is asking whether ChainMail may keep files for you"), "{waits}");
    let (writes, asked) = {
        let chain = chain.lock().unwrap();
        (chain.writes, chain.asked.clone())
    };
    assert_eq!((writes, asked), (0, vec![("alice".to_string(), 16 << 20)]), "what is needed, rounded up; asked BEFORE any write");
    // She says yes to what was asked for: the same thing again goes through.
    chain.lock().unwrap().answers.insert("alice".into(), Some(0));
    let attached: Attached = alice.call("attach", ("report.pdf".to_string(), "application/pdf".to_string(), file.clone())).unwrap();
    assert_eq!((attached.name.as_str(), attached.size), ("report.pdf", file.len() as u64));
    let space: Space = alice.call("space", ()).unwrap();
    // (What is kept is each chunk padded to a bucket's length and sealed: a little more than the file, never less.)
    let kept: u64 = chain.lock().unwrap().files.values().map(|bytes| bytes.len() as u64).sum();
    assert_eq!((space.granted, space.quota, space.used), (true, 16 << 20, kept));
    assert!(kept >= file.len() as u64 && kept <= file.len() as u64 * 17 / 16 + 3 * (256 + 16), "{kept} for {}", file.len());
    {
        let chain = chain.lock().unwrap();
        assert_eq!(chain.files.len(), 3);
        assert_eq!(chain.applied_by("alice").len(), 3);
        for ((account, path), kept) in &chain.files {
            assert!(account == "alice" && path.starts_with("a/") && kept.len() <= 1 << 20);
            assert_eq!(path[2..], psibase_app_keys::sha256(kept).iter().map(|b| format!("{b:02x}")).collect::<String>(), "a chunk is named by its own hash");
            assert!(!has(kept, "PLAIN-MARKER") && !has(kept, "report"));
        }
    }
    let mut message = mail(&["bob"], "The report", "Attached.");
    message.attachments = vec![attached];
    let sent = send(&alice, message);
    assert_eq!(sent.state, state::SENT);
    assert!(!has(&chain.lock().unwrap().mails[&1].body, "report.pdf"), "the file's name is inside the seal");
    sync(&bob);
    assert!(threads(&bob, folder::INBOX, "has:attachment report")[0].attachments);
    let view = thread(&bob, &sent.thread);
    let listed = &view.messages[0].attachments[0];
    assert_eq!((listed.name.as_str(), listed.mime.as_str(), listed.size), ("report.pdf", "application/pdf", file.len() as u64));
    let got: Vec<u8> = bob.call("attachment", (view.messages[0].id.clone(), 0u32)).unwrap();
    assert!(got == file);
    assert!(alice.call::<_, Vec<u8>>("attachment", (view.messages[0].id.clone(), 0u32)).unwrap() == file, "the sender reads their own");
    // Reading cost nothing.
    assert_eq!(chain.lock().unwrap().applied.len(), 4);

    // A chunk changed where it is kept: refused, in words; a chunk that is gone: said so.
    let first = chain.lock().unwrap().files.keys().next().unwrap().clone();
    chain.lock().unwrap().files.get_mut(&first).unwrap()[5] ^= 1;
    assert!(bob.call::<_, Vec<u8>>("attachment", (view.messages[0].id.clone(), 0u32)).unwrap_err().contains("not the file that was sent"));
    chain.lock().unwrap().files.remove(&first);
    assert!(bob.call::<_, Vec<u8>>("attachment", (view.messages[0].id.clone(), 0u32)).unwrap_err().contains("no longer kept"));
    // What cannot be attached.
    assert!(alice.call::<_, Attached>("attach", ("a/b".to_string(), String::new(), vec![1u8])).is_err());
    assert!(alice.call::<_, Attached>("attach", ("empty".to_string(), String::new(), Vec::<u8>::new())).is_err());
    assert!(alice.call::<_, Attached>("attach", ("big".to_string(), String::new(), vec![0u8; 4 * 1024 * 1024 + 1])).unwrap_err().contains("at most 4 MB"));
}

#[test]
fn a_grant_too_small_is_said_before_anything_is_written_and_more_room_lets_the_same_file_through() {
    let chain = chain(&["alice", "bob"], &[]);
    let alice = Peer::start(&chain, "alice");
    open(&alice);
    let file = vec![7u8; 3 * 1024 * 1024];
    let attach = |name: &str| alice.call::<_, Attached>("attach", (name.to_string(), "image/png".to_string(), file.clone()));
    // What the owner met: Files' own question was answered with 1 MiB (what one chunk asks for by itself).
    chain.lock().unwrap().quotas.insert("alice".into(), 1 << 20);
    let said = attach("holiday.png").unwrap_err();
    assert_eq!(said, "files-full: ChainMail needs 2.1 MB more of your Files to keep “holiday.png”. Give it more space in Files, then try again.");
    assert_eq!(chain.lock().unwrap().writes, 0, "nothing was written, so nothing was paid for");
    assert!(chain.lock().unwrap().asked.is_empty(), "with a grant Files asks nothing: the person is sent to Files");
    // She gives it more room in Files; the same file goes through.
    chain.lock().unwrap().quotas.insert("alice".into(), 4 << 20);
    let attached = attach("holiday.png").unwrap();
    assert_eq!(chain.lock().unwrap().writes, 4, "four chunks: a chunk leaves a little room under Files' 1 MiB");
    // The room that is left is too small for a second one: said with what is used counted.
    assert!(attach("again.png").unwrap_err().starts_with("files-full: ChainMail needs 2.1 MB more"), "the same chunks are the same files, but the key is new: new chunks");
    // A person who said no.
    let carol_chain = common::chain(&["carol"], &[]);
    let carol = Peer::start(&carol_chain, "carol");
    open(&carol);
    carol_chain.lock().unwrap().answers.insert("carol".into(), None);
    let no = carol.call::<_, Attached>("attach", ("a.png".to_string(), String::new(), vec![1u8; 10])).unwrap_err();
    assert!(no.starts_with("files-declined: You did not let ChainMail keep files for you"), "{no}");
    // She gave less than was asked for: said, nothing written.
    carol_chain.lock().unwrap().answers.insert("carol".into(), Some(1 << 20));
    let less = carol.call::<_, Attached>("attach", ("b.png".to_string(), String::new(), file.clone())).unwrap_err();
    assert!(less.starts_with("files-full: ChainMail needs 2.1 MB more"), "{less}");
    assert_eq!(carol_chain.lock().unwrap().writes, 0);
    // The message with the attachment that did go is sent as ever.
    let mut message = mail(&["bob"], "Pictures", "One picture.");
    message.attachments = vec![attached];
    assert!(send(&alice, message).refused.is_empty());
}

/// The sealed text of what the chain keeps for `to`.
fn kept_text(chain: &Shared, to: &str) -> Vec<usize> {
    let chain = chain.lock().unwrap();
    chain
        .mails
        .values()
        .filter(|kept| kept.to.iter().any(|name| name == to))
        .map(|kept| sealed_text(&kept.body))
        .collect()
}

#[test]
fn what_the_chain_keeps_is_padded_or_exactly_what_was_compressed_as_the_sender_set() {
    let chain = chain(&["alice", "bob"], &[]);
    let (alice, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    open(&alice);
    open(&bob);
    let words = "The same words, sent twice: once hidden in a crowd of lengths, once exactly as long as they are. ".repeat(9);
    // As it comes: the length is hidden. The sealed text is one of the ladder's lengths and the seal's 16.
    assert!(alice.call::<_, Settings>("settings", ()).unwrap().hide_length);
    send(&alice, mail(&["bob"], "Hidden", &words));
    let hidden = kept_text(&chain, "bob")[0];
    assert_eq!(mail_core::pack::bucket(hidden - 16), hidden - 16);
    // Off: the count, the compressed bytes, the seal's 16, and not a byte more.
    let mut settings: Settings = alice.call("settings", ()).unwrap();
    settings.hide_length = false;
    alice.call::<_, ()>("set_settings", (settings,)).unwrap();
    send(&alice, mail(&["bob"], "Shown!", &words));
    let shown = kept_text(&chain, "bob")[1];
    assert!(shown < hidden, "{shown} < {hidden}");
    assert_ne!(mail_core::pack::bucket(shown - 16), shown - 16, "a length of its own");
    assert!(hidden - shown < 256 && mail_core::pack::bucket(shown - 16) == hidden - 16, "the same words, the next step of the ladder up: {shown} {hidden}");
    // He reads both, whatever he set himself.
    assert_eq!(sync(&bob), 2);
    for subject in ["Hidden", "Shown!"] {
        let line = threads(&bob, folder::INBOX, subject).remove(0);
        assert_eq!(thread(&bob, &line.thread).messages[0].body, words);
    }
}

#[test]
fn the_settings_are_one_sealed_file_in_the_accounts_files_and_its_other_devices_have_them() {
    let chain = chain(&["alice"], &[]);
    let phone = Peer::start(&chain, "alice");
    open(&phone);
    let mut settings: Settings = phone.call("settings", ()).unwrap();
    settings.signature = "Alice, from the hills".to_string();
    settings.hide_length = false;
    // No room in Files yet: nobody is asked anything, the settings hold on this device, and why is said.
    phone.call::<_, ()>("set_settings", (settings.clone(),)).unwrap();
    let note: String = phone.call("settings_note", ()).unwrap();
    assert!(note.starts_with("These settings are kept on this device only for now.") && note.contains("no room in your Files"), "{note}");
    assert!(chain.lock().unwrap().asked.is_empty() && chain.lock().unwrap().files.is_empty());
    assert_eq!(phone.call::<_, Settings>("settings", ()).unwrap(), settings);
    // With room: one file, one write, nothing of it in the clear.
    chain.lock().unwrap().quotas.insert("alice".into(), 1 << 20);
    phone.call::<_, ()>("set_settings", (settings.clone(),)).unwrap();
    assert_eq!(phone.call::<_, String>("settings_note", ()).unwrap(), "");
    {
        let chain = chain.lock().unwrap();
        let file = &chain.files[&("alice".to_string(), "settings".to_string())];
        assert!(chain.files.len() == 1 && chain.writes == 1 && !has(file, "hills") && !has(file, "Alice"));
    }
    // Her laptop (the same passkey, nothing kept) has them when it opens.
    let laptop = Peer::start(&chain, "alice");
    open(&laptop);
    assert_eq!(laptop.call::<_, Settings>("settings", ()).unwrap(), settings);
    // What is set later on the laptop is what the phone has when it is next opened; the newer holds.
    laptop.on(|host| host.wait(60_000));
    settings.signature = "Alice".to_string();
    settings.hide_length = true;
    laptop.call::<_, ()>("set_settings", (settings.clone(),)).unwrap();
    let store = phone.stop();
    let phone = Peer::start_with(&chain, "alice", store, 0);
    open(&phone);
    assert_eq!(phone.call::<_, Settings>("settings", ()).unwrap(), settings);
    // A file somebody changed is not believed: the device keeps what it had.
    chain.lock().unwrap().files.get_mut(&("alice".to_string(), "settings".to_string())).unwrap()[40] ^= 1;
    let store = phone.stop();
    let phone = Peer::start_with(&chain, "alice", store, 0);
    assert!(open(&phone).open);
    assert_eq!(phone.call::<_, Settings>("settings", ()).unwrap(), settings);
}
