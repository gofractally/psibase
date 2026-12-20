//! What Mail's plugin keeps on the device and what a read then costs, over
//! the played world (`common`): the node queries, the files fetched, the
//! bytes of them and the asks of the vault are COUNTED here, for a read
//! that finds nothing new and for one that finds one new letter; how a
//! folder of parts fills and is cut; that the old one-file form is not
//! read and goes; and that the device's rows say nothing.
//!
//! Every test is played by each cast (`pen::casts`): short names, a hashed
//! sender with a readable reader, and a hashed reader.

mod common;

use common::pen::{
    box_asks, casts, hex, id, letter, part_for, put_part, reads, store_asks, Cast, THEN_MS,
};
use common::World;
use mail_client_plugin::api::{self, Head, Letter};
use psibase_client_plugin::badge::Badge;

/// How many BOXES `user`'s vault was asked to open, over all its asks.
fn boxes_asked(world: &World, user: &str) -> usize {
    let start = format!("vault {user} ");
    world
        .log
        .iter()
        .filter(|line| line.starts_with(&start))
        .filter(|line| !line.ends_with(" seal") && !line.ends_with(" open"))
        .map(|line| line.rsplit(' ').next().unwrap().parse::<usize>().unwrap())
        .sum()
}

/// The files the plugin fetched, by the log: each line's path.
fn fetched_paths(world: &World) -> Vec<String> {
    world
        .log
        .iter()
        .filter(|line| line.starts_with("files read"))
        .map(|line| line.rsplit(' ').next().unwrap().to_string())
        .collect()
}

/// The content ids the plugin asked for that are of the path `path`, of anybody's files.
fn asked_of(world: &World, path: &str) -> usize {
    world
        .asked_ids
        .iter()
        .filter(|asked| asked.rsplit(' ').next() == Some(path))
        .count()
}

/// The bytes of the part `n` of `from`'s letters for `to`, as stored.
fn part_len(world: &World, from: &str, to: &str, n: u32) -> usize {
    world.files[&(from.to_string(), part_for(to, n))].len()
}

/// What starts a new count: nothing is logged, fetched or asked yet.
fn clear(world: &mut World) {
    world.log.clear();
    world.fetched.clear();
    world.asked_ids.clear();
}

/// The rows of the device table `table` of `user`.
fn rows(world: &World, user: &str, table: &str) -> usize {
    world
        .devices
        .get(user)
        .and_then(|store| store.tables.get(table))
        .map_or(0, |rows| rows.len())
}

/// TEN LETTERS in the part `n` of `from`'s letters for `to`.
fn ten(from: &str, to: &str, n: u32, salt: u8) -> Vec<Letter> {
    (0..10u8)
        .map(|at| {
            letter(
                from,
                to,
                id([salt, n as u8, 0x0a], at),
                THEN_MS + 1000 * (salt as u64 * 100 + at as u64),
                &format!("Letter {at} of sender {salt}"),
            )
        })
        .collect()
}

/// The part `n` of `from`'s letters for `to` is given letters until it is FULL (`PART_FULL` bytes or
/// more). How many it took.
fn full_part(world: &mut World, from: &str, to: &str, n: u32, salt: u8) -> usize {
    let mut letters = Vec::new();
    loop {
        let at = letters.len() as u8;
        letters.push(letter(
            from,
            to,
            id([salt, n as u8, 0xf0], at),
            THEN_MS + 1000 * (salt as u64 * 100 + at as u64),
            &format!("Letter {at} of the full part {n}"),
        ));
        put_part(world, from, to, n, &letters, salt);
        if part_len(world, from, to, n) >= api::PART_FULL {
            return letters.len();
        }
        assert!(letters.len() < 200, "a part never fills");
    }
}

/// The nineteen other senders of the scene.
fn others() -> Vec<String> {
    ('a'..='s')
        .map(|letter| format!("sender{letter}"))
        .collect()
}

/// THE SCENE: twenty accounts wrote to one. Nineteen left ten letters each, in one part; the twentieth
/// (the cast's writer) left two full parts and ten letters in a third. What each read of the inbox asks
/// of the node, of Files and of the vault is counted: the first on a device, one that finds nothing new
/// (by the module as it stands, and by a module started new), and one that finds ONE new letter.
#[test]
fn a_read_of_the_inbox_asks_for_what_changed_and_for_nothing_else() {
    for c in casts() {
        a_read_of_the_inbox_asks_for_what_changed_and_for_nothing_else_by(c);
    }
}

fn a_read_of_the_inbox_asks_for_what_changed_and_for_nothing_else_by(c: Cast) {
    let others = others();
    let mut names: Vec<&str> = others.iter().map(String::as_str).collect();
    names.extend([c.alice, c.bob]);
    let mut world = World::with(&names);
    let mut total = 0;
    for (at, sender) in others.iter().enumerate() {
        let salt = at as u8 + 1;
        put_part(
            &mut world,
            sender,
            c.bob,
            0,
            &ten(sender, c.bob, 0, salt),
            salt,
        );
        total += 10;
    }
    total += full_part(&mut world, c.alice, c.bob, 0, 20);
    total += full_part(&mut world, c.alice, c.bob, 1, 20);
    let newest = ten(c.alice, c.bob, 2, 20);
    put_part(&mut world, c.alice, c.bob, 2, &newest, 20);
    total += 10;
    assert!(part_len(&world, c.alice, c.bob, 2) < api::PART_FULL);
    let stored: usize = world
        .files
        .iter()
        .filter(|((_, path), _)| path.starts_with("to/"))
        .map(|(_, bytes)| bytes.len())
        .sum();

    // THE FIRST READ ON A DEVICE: one query, one list of ids (a head and a part for each sender), every
    // part once, and the vault asked once for the store and once for all the boxes.
    let inbox = world.inbox(c.bob);
    assert_eq!((inbox.letters.len(), inbox.unopened), (total, 0));
    assert_eq!(reads(&world), 1);
    assert_eq!(world.count("query"), 1);
    assert_eq!(world.count("files ids_of"), 1);
    assert_eq!(world.count("files ids_of 40"), 1);
    assert_eq!(world.count("files read"), 22, "{:?}", fetched_paths(&world));
    assert_eq!(world.fetched.iter().sum::<usize>(), stored);
    // (The ids of the parts after a full one are asked one by one: the two after the writer's first.)
    assert_eq!(world.count("files id_of"), 2);
    assert_eq!(world.count("files list"), 0);
    assert_eq!((store_asks(&world, c.bob), box_asks(&world, c.bob)), (1, 1));
    assert_eq!(boxes_asked(&world, c.bob), total);

    // NOTHING NEW, the module as it stands: the query and the one list of ids. No file, no byte, no
    // ask of the vault, and nothing written on the device.
    clear(&mut world);
    let writes = world.table_writes;
    let inbox = world.inbox_checked(c.bob).unwrap();
    assert_eq!((inbox.letters.len(), inbox.unopened), (total, 0));
    assert_eq!(reads(&world), 1);
    assert_eq!(world.count("query"), 1);
    assert_eq!(world.count("files"), 1, "{:?}", world.log);
    assert_eq!(world.count("files ids_of 40"), 1);
    assert_eq!(world.fetched, Vec::<usize>::new());
    assert_eq!(world.count("vault"), 0);
    assert_eq!(world.table_writes, writes);
    // The part asked about is each sender's NEWEST: the writer's third, and neither of its full ones.
    assert_eq!(world.asked_ids.len(), 40);
    assert_eq!(asked_of(&world, &part_for(c.bob, 0)), 19);
    assert_eq!(asked_of(&world, &part_for(c.bob, 1)), 0);
    assert_eq!(asked_of(&world, &part_for(c.bob, 2)), 1);
    assert_eq!(
        asked_of(&world, &api::head_path(c.bob).unwrap()),
        20,
        "{:?}",
        world.asked_ids
    );

    // NOTHING NEW, a module started new on the same device: the same, and the vault opens the store. No
    // box is put to it.
    clear(&mut world);
    let inbox = world.inbox(c.bob);
    assert_eq!((inbox.letters.len(), inbox.unopened), (total, 0));
    assert_eq!(reads(&world), 1);
    assert_eq!(world.count("files"), 1, "{:?}", world.log);
    assert_eq!(world.fetched, Vec::<usize>::new());
    assert_eq!(world.count(&format!("vault {} open", c.bob)), 1);
    assert_eq!(world.count("vault"), 1, "{:?}", world.log);

    // ONE NEW LETTER, in the writer's newest part: that part is fetched and no other, and the vault is
    // asked for ONE box.
    let mut with_one = newest.clone();
    with_one.push(letter(
        c.alice,
        c.bob,
        id([20, 2, 0x0b], 1),
        THEN_MS + 5_000_000,
        "The one that is new",
    ));
    put_part(&mut world, c.alice, c.bob, 2, &with_one, 20);
    clear(&mut world);
    let inbox = world.inbox_checked(c.bob).unwrap();
    assert_eq!((inbox.letters.len(), inbox.unopened), (total + 1, 0));
    assert_eq!(
        inbox
            .letters
            .iter()
            .filter(|row| row.subject == "The one that is new" && row.unread)
            .count(),
        1
    );
    assert_eq!(reads(&world), 1);
    assert_eq!(world.count("query"), 1);
    assert_eq!(world.count("files ids_of 40"), 1);
    assert_eq!(fetched_paths(&world), [part_for(c.bob, 2)]);
    assert_eq!(world.fetched, [part_len(&world, c.alice, c.bob, 2)]);
    assert_eq!(world.count("files"), 2, "{:?}", world.log);
    assert_eq!((store_asks(&world, c.bob), box_asks(&world, c.bob)), (0, 1));
    assert_eq!(boxes_asked(&world, c.bob), 1);
}

/// A body of `len` characters that is no other letter's (`n`).
fn body(n: usize, len: usize) -> String {
    let mut text = format!("Body {n}. ");
    while text.len() < len {
        text.push_str("All the words of it. ");
    }
    text.truncate(len);
    text
}

/// The parts of `from`'s letters for `to` that are stored: each one's number and bytes.
fn parts_of(world: &World, from: &str, to: &str) -> Vec<(u32, usize)> {
    let folder = part_for(to, 0);
    let folder = folder.strip_suffix('0').unwrap();
    let mut parts: Vec<(u32, usize)> = world
        .files
        .iter()
        .filter(|((owner, _), _)| owner == from)
        .filter_map(|((_, path), bytes)| {
            let number = path.strip_prefix(folder)?.parse::<u32>().ok()?;
            Some((number, bytes.len()))
        })
        .collect();
    parts.sort();
    parts
}

/// A SEND reads the newest part and writes one part, however many letters went before: the newest
/// where it is not full, the one after it where it is. A part that is full is never written again.
#[test]
fn a_send_reads_one_part_and_writes_one() {
    for c in casts() {
        a_send_reads_one_part_and_writes_one_by(c);
    }
}

fn a_send_reads_one_part_and_writes_one_by(c: Cast) {
    let mut world = World::with(&[c.alice, c.bob]);
    let mut subjects = Vec::new();
    for n in 0..7usize {
        // THE RULE, from the files as they stand: the newest part takes the letter unless it is full.
        let before = parts_of(&world, c.alice, c.bob);
        let frozen: Vec<Vec<u8>> = before
            .iter()
            .map(|(number, _)| {
                world.files[&(c.alice.to_string(), part_for(c.bob, *number))].clone()
            })
            .collect();
        let expected = match before.last() {
            None => 0,
            Some((number, bytes)) if *bytes >= api::PART_FULL => number + 1,
            Some((number, _)) => *number,
        };
        clear(&mut world);
        let subject = format!("Number {n}");
        world
            .send(c.alice, c.bob, &subject, &body(n, 3000), "")
            .unwrap();
        subjects.push(subject);
        let written: Vec<&String> = world
            .log
            .iter()
            .filter(|line| line.starts_with("write") || line.starts_with("remove"))
            .collect();
        assert_eq!(
            written,
            [&format!("write {} {}", c.alice, part_for(c.bob, expected))],
            "letter {n}"
        );
        let read = match before.last() {
            None => Vec::new(),
            Some((number, _)) => vec![part_for(c.bob, *number)],
        };
        assert_eq!(fetched_paths(&world), read, "letter {n}");
        // (The folder is listed once; where there is none yet, the folder above it too.)
        assert_eq!(
            world.count("files list"),
            if before.is_empty() { 2 } else { 1 },
            "letter {n}"
        );
        assert_eq!(world.count("files id_of"), 1, "letter {n}");
        for ((number, _), bytes) in before.iter().zip(&frozen) {
            if *number != expected {
                assert_eq!(
                    &world.files[&(c.alice.to_string(), part_for(c.bob, *number))],
                    bytes,
                    "part {number} at letter {n}"
                );
            }
        }
    }
    // (Seven letters of this size are more than one part: the rule above was not held on one file.)
    let parts = parts_of(&world, c.alice, c.bob);
    assert!(parts.len() >= 3, "{parts:?}");
    assert!(parts[..parts.len() - 1]
        .iter()
        .all(|(_, bytes)| *bytes >= api::PART_FULL));

    // THE WRITER'S DEVICE KEPT EACH as it stored it: its letters sent are all there, and no part is
    // fetched for them and no box put to the vault.
    clear(&mut world);
    let sent = world.sent(c.alice);
    // (All were written in one played millisecond: their order among themselves says nothing.)
    subjects.sort();
    let mut found: Vec<&str> = sent.iter().map(|row| row.subject.as_str()).collect();
    found.sort();
    assert_eq!(found, subjects);
    assert_eq!(fetched_paths(&world), Vec::<String>::new());
    assert_eq!(box_asks(&world, c.alice), 0);

    // THE READER finds all seven, in every part.
    let inbox = world.inbox(c.bob);
    let mut found: Vec<&str> = inbox
        .letters
        .iter()
        .map(|row| row.subject.as_str())
        .collect();
    found.sort();
    assert_eq!(found, subjects);
}

/// THE CUT. A sender's parts for one account stay within `MAX_KEPT` bytes: past it the oldest parts are
/// REMOVED from its files and the folder's `head` says which part is the first now, written before the
/// parts go. A reader that kept the parts from the start holds nothing of a part before the first and
/// asks for none of them; a reader that starts from nothing starts at the first.
#[test]
fn past_the_most_bytes_the_oldest_parts_go_and_no_reader_asks_for_them() {
    for c in casts() {
        past_the_most_bytes_the_oldest_parts_go_and_no_reader_asks_for_them_by(c);
    }
}

fn past_the_most_bytes_the_oldest_parts_go_and_no_reader_asks_for_them_by(c: Cast) {
    const LETTERS: usize = 34;
    const READ_AT: usize = 20;
    let mut world = World::with(&[c.alice, c.bob]);
    let head = api::head_path(c.bob).unwrap();
    // (A letter of this size is a part by itself.)
    let mut sizes = Vec::new();
    for n in 0..LETTERS {
        if n == READ_AT {
            // THE READER READS while nothing was cut: it keeps the parts 0 to 19.
            assert!(!world
                .files
                .contains_key(&(c.alice.to_string(), head.clone())));
            let inbox = world.inbox(c.bob);
            assert_eq!(inbox.letters.len(), READ_AT);
            assert_eq!(rows(&world, c.bob, "MailBox"), READ_AT);
        }
        world
            .send(c.alice, c.bob, &format!("Number {n}"), &body(n, 16_000), "")
            .unwrap();
        let parts = parts_of(&world, c.alice, c.bob);
        let (number, bytes) = *parts.last().unwrap();
        assert_eq!(number as usize, n, "one part for one letter of this size");
        sizes.push(bytes as u64);
        // THE BOUND holds after every send.
        let kept: u64 = parts.iter().map(|(_, bytes)| *bytes as u64).sum();
        assert!(kept <= api::MAX_KEPT, "{kept} bytes after letter {n}");
    }
    // WHICH PART IS THE FIRST, from the sizes alone: the oldest go until the rest is within the bound.
    let mut first = 0usize;
    while sizes[first..].iter().sum::<u64>() > api::MAX_KEPT {
        first += 1;
    }
    assert!(first > 1, "the scene cuts more than one part: {first}");
    assert!(first < READ_AT);
    let parts = parts_of(&world, c.alice, c.bob);
    assert_eq!(
        parts
            .iter()
            .map(|(number, _)| *number as usize)
            .collect::<Vec<_>>(),
        (first..LETTERS).collect::<Vec<_>>(),
        "the parts before the first are removed, and no other"
    );
    let said: Head = psio::from_pssz(&world.files[&(c.alice.to_string(), head.clone())]).unwrap();
    assert_eq!(said.first as usize, first);
    // THE WRITER'S OWN DEVICE dropped the letters of the parts it removed, with no read in between.
    assert_eq!(rows(&world, c.alice, "MailBox"), LETTERS - first);

    // THE READER THAT KEPT THE PARTS 0 TO 19: reads the head and the parts that are new, asks for no
    // part before the first, and holds no letter of one.
    clear(&mut world);
    let inbox = world.inbox(c.bob);
    let mut found: Vec<&str> = inbox
        .letters
        .iter()
        .map(|row| row.subject.as_str())
        .collect();
    found.sort();
    let mut expected: Vec<String> = (first..LETTERS).map(|n| format!("Number {n}")).collect();
    expected.sort();
    assert_eq!(found, expected);
    assert_eq!(rows(&world, c.bob, "MailBox"), LETTERS - first);
    for gone in 0..first as u32 {
        assert_eq!(asked_of(&world, &part_for(c.bob, gone)), 0, "part {gone}");
    }
    let mut fetched = fetched_paths(&world);
    fetched.sort();
    let mut expected: Vec<String> = (READ_AT as u32..LETTERS as u32)
        .map(|n| part_for(c.bob, n))
        .collect();
    expected.push(head.clone());
    expected.sort();
    assert_eq!(fetched, expected);
    assert_eq!(boxes_asked(&world, c.bob), LETTERS - READ_AT);

    // AND AGAIN: nothing.
    clear(&mut world);
    let inbox = world.inbox_checked(c.bob).unwrap();
    assert_eq!(inbox.letters.len(), LETTERS - first);
    assert_eq!(fetched_paths(&world), Vec::<String>::new());
    assert_eq!(world.count("vault"), 0);

    // A READER THAT STARTS FROM NOTHING (another device): starts at the first.
    world.devices.remove(c.bob);
    clear(&mut world);
    let inbox = world.inbox(c.bob);
    assert_eq!(inbox.letters.len(), LETTERS - first);
    // (It knows no first part before it has the head, and asks the two ids in ONE list: so the id of
    // the part 0 is asked for once, is answered "none", and nothing of that part is fetched. No other
    // part before the first is asked about.)
    assert_eq!(asked_of(&world, &part_for(c.bob, 0)), 1);
    for gone in 1..first as u32 {
        assert_eq!(asked_of(&world, &part_for(c.bob, gone)), 0, "part {gone}");
    }
    let mut fetched = fetched_paths(&world);
    fetched.sort();
    let mut expected: Vec<String> = (first as u32..LETTERS as u32)
        .map(|n| part_for(c.bob, n))
        .collect();
    expected.push(head.clone());
    expected.sort();
    assert_eq!(fetched, expected);

    // THE WRITER'S OWN LETTERS SENT are the ones that are stored.
    let sent = world.sent(c.alice);
    assert_eq!(sent.len(), LETTERS - first);
    assert_eq!(rows(&world, c.alice, "MailBox"), LETTERS - first);

    // The head was written BEFORE the first part went.
    world.log.clear();
    let mut world = World::with(&[c.alice, c.bob]);
    for n in 0..LETTERS {
        world.log.clear();
        world
            .send(c.alice, c.bob, &format!("Number {n}"), &body(n, 16_000), "")
            .unwrap();
        let changes: Vec<String> = world
            .log
            .iter()
            .filter(|line| line.starts_with("write") || line.starts_with("remove"))
            .cloned()
            .collect();
        if changes.len() > 1 {
            assert_eq!(
                changes[..2],
                [
                    format!("write {} {}", c.alice, part_for(c.bob, n as u32)),
                    format!("write {} {head}", c.alice),
                ],
                "letter {n}"
            );
            assert!(changes[2..]
                .iter()
                .all(|line| line.starts_with(&format!("remove {} ", c.alice))));
            assert!(changes.len() > 2, "a head with no part removed");
        }
    }
}

/// THE OLD FORM (one file `to/<name>` for all the letters of a pair) is not read by anybody, and the
/// sender's next letter to that account removes it. The letters in it are no longer shown.
#[test]
fn the_old_one_file_form_is_not_read_and_goes_at_the_next_send() {
    for c in casts() {
        the_old_one_file_form_is_not_read_and_goes_at_the_next_send_by(c);
    }
}

fn the_old_one_file_form_is_not_read_and_goes_at_the_next_send_by(c: Cast) {
    let mut world = World::with(&[c.alice, c.bob]);
    let first = part_for(c.bob, 0);
    let old = first.strip_suffix("/0").unwrap().to_string();
    world.files.insert(
        (c.alice.to_string(), old.clone()),
        b"the letters as one file".to_vec(),
    );
    world
        .notices
        .insert((c.bob.to_string(), c.alice.to_string()));

    // THE READER asks about the folder's head and first part, finds neither, and fetches nothing.
    let inbox = world.inbox(c.bob);
    assert_eq!((inbox.letters.len(), inbox.unopened), (0, 0));
    assert_eq!(asked_of(&world, &old), 0);
    assert_eq!(world.asked_ids.len(), 2, "{:?}", world.asked_ids);
    assert_eq!(fetched_paths(&world), Vec::<String>::new());

    // THE WRITER'S LETTERS SENT: the one list of its folder, and no file.
    clear(&mut world);
    assert_eq!(world.sent(c.alice).len(), 0);
    assert_eq!(world.count("files list"), 1);
    assert_eq!(fetched_paths(&world), Vec::<String>::new());
    assert!(world
        .files
        .contains_key(&(c.alice.to_string(), old.clone())));

    // THE NEXT SEND removes the file and then stores the letter in the first part.
    clear(&mut world);
    world
        .send(c.alice, c.bob, "The new form", "Hello.", "")
        .unwrap();
    let changes: Vec<&String> = world
        .log
        .iter()
        .filter(|line| line.starts_with("write") || line.starts_with("remove"))
        .collect();
    assert_eq!(
        changes,
        [
            &format!("remove {} {old}", c.alice),
            &format!("write {} {first}", c.alice)
        ]
    );
    assert!(!world
        .files
        .contains_key(&(c.alice.to_string(), old.clone())));
    assert_eq!(fetched_paths(&world), Vec::<String>::new());

    let inbox = world.inbox(c.bob);
    assert_eq!(inbox.letters.len(), 1);
    assert_eq!(inbox.letters[0].subject, "The new form");

    // AND THE ONE AFTER removes nothing.
    clear(&mut world);
    world.send(c.alice, c.bob, "Again", "Hello.", "").unwrap();
    assert_eq!(world.count("remove"), 0);
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|window| window == needle)
}

/// WHAT IS ON THE DEVICE: three tables and no other, and no row of them says a letter, an account or
/// a letter's id. That a letter was opened is kept there too, and is found by a module started new.
#[test]
fn the_devices_rows_say_nothing_and_keep_what_was_opened() {
    for c in casts() {
        the_devices_rows_say_nothing_and_keep_what_was_opened_by(c);
    }
}

fn the_devices_rows_say_nothing_and_keep_what_was_opened_by(c: Cast) {
    let mut world = World::with(&[c.alice, c.bob]);
    let (one, two) = (id([7, 7, 7], 1), id([7, 7, 7], 2));
    put_part(
        &mut world,
        c.alice,
        c.bob,
        0,
        &[
            letter(c.alice, c.bob, one.clone(), THEN_MS, "Quarterly figures"),
            letter(c.alice, c.bob, two.clone(), THEN_MS + 1000, "Harbour plans"),
        ],
        1,
    );
    let inbox = world.inbox(c.bob);
    assert_eq!(inbox.letters.iter().filter(|row| row.unread).count(), 2);
    world
        .again(c.bob, "mark_read", psio::to_pssz(&(hex(&one),)))
        .unwrap();
    world
        .send(c.bob, c.alice, "Tide tables", "They are attached.", "")
        .unwrap();

    let store = &world.devices[c.bob];
    assert_eq!(
        store.tables.keys().map(String::as_str).collect::<Vec<_>>(),
        ["DeviceStoreSecret", "MailBox", "MailFile"]
    );
    assert_eq!(store.tables["MailBox"].len(), 3);
    assert_eq!(store.tables["MailFile"].len(), 2);
    assert_eq!(store.tables["DeviceStoreSecret"].len(), 1);
    let alice = common::number(c.alice).to_le_bytes();
    let words: [&[u8]; 9] = [
        b"Quarterly",
        b"Harbour",
        b"Tide",
        b"attached",
        b"The body of",
        c.alice.as_bytes(),
        &alice,
        &one,
        &two,
    ];
    for (table, rows) in &store.tables {
        for (key, value) in rows {
            for word in words {
                assert!(!contains(key, word), "{word:?} in a key of {table}");
                assert!(!contains(value, word), "{word:?} in a row of {table}");
            }
        }
    }

    // A MODULE STARTED NEW: the letter that was opened is opened, the other is not, and nothing is
    // fetched or put to the vault for either.
    clear(&mut world);
    let inbox = world.inbox(c.bob);
    let unread = |id: &[u8]| {
        inbox
            .letters
            .iter()
            .find(|row| row.id == hex(id))
            .unwrap()
            .unread
    };
    assert_eq!((unread(&one), unread(&two)), (false, true));
    assert_eq!(fetched_paths(&world), Vec::<String>::new());
    assert_eq!(box_asks(&world, c.bob), 0);
}

/// THE STORE'S SECRET NO LONGER OPENS (the account's keys are others): the device starts over. What it
/// kept is erased, the letters are fetched and opened again, and every letter is unread again.
#[test]
fn a_store_that_no_longer_opens_is_started_over() {
    for c in casts() {
        a_store_that_no_longer_opens_is_started_over_by(c);
    }
}

fn a_store_that_no_longer_opens_is_started_over_by(c: Cast) {
    let mut world = World::with(&[c.alice, c.bob]);
    let (one, two) = (id([8, 8, 8], 1), id([8, 8, 8], 2));
    put_part(
        &mut world,
        c.alice,
        c.bob,
        0,
        &[
            letter(c.alice, c.bob, one.clone(), THEN_MS, "One"),
            letter(c.alice, c.bob, two.clone(), THEN_MS + 1000, "Two"),
        ],
        1,
    );
    assert_eq!(world.inbox(c.bob).letters.len(), 2);
    world
        .again(c.bob, "mark_read", psio::to_pssz(&(hex(&one),)))
        .unwrap();
    let before = world.devices[c.bob].clone();

    *world.generation.entry(c.bob.to_string()).or_default() += 1;
    clear(&mut world);
    let inbox = world.inbox(c.bob);
    assert_eq!(inbox.letters.len(), 2);
    assert_eq!(inbox.letters.iter().filter(|row| row.unread).count(), 2);
    assert_eq!(world.count(&format!("vault {} open", c.bob)), 1);
    assert_eq!(world.count(&format!("vault {} seal", c.bob)), 1);
    assert_eq!(fetched_paths(&world), [part_for(c.bob, 0)]);
    assert_eq!(boxes_asked(&world, c.bob), 2);
    // Nothing of the old store is left beside the new one.
    let after = &world.devices[c.bob];
    assert_eq!(
        (
            after.tables["MailBox"].len(),
            after.tables["MailFile"].len()
        ),
        (2, 1)
    );
    assert_eq!(after.tables["DeviceStoreSecret"].len(), 1);
    for (table, rows) in &before.tables {
        for (key, value) in rows {
            assert_ne!(after.tables[table].get(key), Some(value), "{table}");
        }
    }

    // And the new one opens: a module started new fetches nothing.
    clear(&mut world);
    assert_eq!(world.inbox(c.bob).letters.len(), 2);
    assert_eq!(fetched_paths(&world), Vec::<String>::new());
    assert_eq!(world.count(&format!("vault {} seal", c.bob)), 0);
    assert_eq!(world.count(&format!("vault {} open", c.bob)), 1);
}

/// THE BADGE, with a store on the device. Mail's own view is answered from it (the vault opens the
/// store, and no box is put to it). Another app's plugin or view is refused before anything is asked:
/// the vault is not asked and the device's rows stay as they are.
#[test]
fn the_badge_opens_the_store_for_mails_own_view_and_for_nobody_else() {
    for c in casts() {
        the_badge_opens_the_store_for_mails_own_view_and_for_nobody_else_by(c);
    }
}

fn the_badge_opens_the_store_for_mails_own_view_and_for_nobody_else_by(c: Cast) {
    let mut world = World::with(&[c.alice, c.bob]);
    put_part(
        &mut world,
        c.alice,
        c.bob,
        0,
        &[
            letter(c.alice, c.bob, id([9, 9, 9], 1), THEN_MS, "One"),
            letter(c.alice, c.bob, id([9, 9, 9], 2), THEN_MS + 1000, "Two"),
        ],
        1,
    );
    assert_eq!(world.inbox(c.bob).letters.len(), 2);
    let kept = world.devices[c.bob].clone();
    let writes = world.table_writes;

    for (from, origin) in [
        ("tokens", "tokens"),
        ("tokens/view", "tokens"),
        ("tokens", "mail"),
    ] {
        clear(&mut world);
        let answer = world.call_from(c.bob, from, origin, "badge", psio::to_pssz(&()));
        assert!(answer.is_err(), "{from} on a page of {origin}");
        assert_eq!(
            world.log,
            Vec::<String>::new(),
            "{from} on a page of {origin}"
        );
        assert_eq!(world.devices[c.bob], kept, "{from} on a page of {origin}");
        assert_eq!(world.table_writes, writes);
    }

    clear(&mut world);
    let badge: Badge =
        psio::from_pssz(&world.call(c.bob, "badge", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(badge.count, 2);
    assert_eq!(world.count(&format!("vault {} open", c.bob)), 1);
    assert_eq!(world.count("vault"), 1, "{:?}", world.log);
    assert_eq!(fetched_paths(&world), Vec::<String>::new());
    assert_eq!(world.devices[c.bob], kept);
}
