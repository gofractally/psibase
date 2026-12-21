//! WHAT TEAMS KEEPS ON THE DEVICE of what it read in the members' files
//! (`kept`), and what a start asks Files for with it: the id of each
//! member's folder first, the folder's list where that is another, and a
//! part only where what is kept of it is not what its owner stores. And
//! what a start asks THE DEVICE: the table of the members' files once and
//! whole, a hundred rows a page, and no row of it by its key.
//!
//! The teammates here write with their own devices and their own keys.
//! Where a test must write what no plugin of this app writes (forty full
//! parts, a full part stored again with less in it, a member under the
//! text of its number), a pen of the test's writes it into the teammate's
//! file (`World::rewrite_part`).
//!
//! NO REAL FILES ANSWERS HERE: the kit plays its interface (`common`).

mod common;
use common::*;
use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::names::AccountNumber;
use std::collections::BTreeSet;
use teams_client_plugin::api::{Found, History, Line, NewMessage, NewPicture, Thread, MAX_TEXT};
use teams_client_plugin::fold::{Entry, Stored, CLOSED, DAY_MS, TEXT};

/// Who plays: the person whose page it is, two teammates, and one who is
/// on no team.
struct Cast {
    me: &'static str,
    bobby: &'static str,
    carol: &'static str,
    dana: &'static str,
}

/// EVERY TEST IS PLAYED TWICE. An account is compared by its NUMBER, never
/// by its text: once the person signed in (and a teammate) has a name that
/// IS its number's text, and once a name too long to be held in a number,
/// whose number is made from it another way.
const CASTS: [Cast; 2] = [
    Cast {
        me: "alice-4821",
        bobby: "bobby-7302",
        carol: "carol-5503",
        dana: "dana-6614",
    },
    Cast {
        me: "alexandra-whitfield-4821",
        bobby: "bartholomew-quince-7302",
        carol: "carol-5503",
        dana: "danielle-okonkwo-6614",
    },
];

fn each(play: impl Fn(&Cast)) {
    for cast in &CASTS {
        eprintln!("played with {} signed in", cast.me);
        play(cast);
    }
}

/// A time `n` minutes after the devices' clocks begin.
fn minute(n: u64) -> u64 {
    START_MS + n * 60_000
}

/// The text of an account's NUMBER alone: the name itself where the name
/// is its number's text, else `#` and thirteen characters.
fn numbered(account: &str) -> String {
    AccountNumber::from_text(account).unwrap().text()
}

/// The plugin is started again on the person's own device.
fn again(world: &World, peer: Peer) -> Peer {
    let user = peer.user.clone();
    drop(peer);
    world.device(&user)
}

struct Scene {
    world: World,
    me: Peer,
    bobby: Peer,
    team: String,
}

/// The person made the team "Garden" with a channel "plans" beside its
/// first one ("general"); bobby and carol joined. The person's device runs,
/// and bobby's.
fn garden(cast: &Cast) -> Scene {
    let world = World::new();
    let me = world.device(cast.me);
    let team = me.create_team("Garden");
    me.create_channel(&team, "plans");
    me.invite(&team, cast.bobby);
    me.invite(&team, cast.carol);
    let bobby = world.device(cast.bobby);
    assert_eq!(bobby.join(cast.me), team);
    let carol = world.device(cast.carol);
    assert_eq!(carol.join(cast.me), team);
    Scene {
        world,
        me,
        bobby,
        team,
    }
}

/// A line that fills a part by itself: "<member>/<n>" and 8,200 bytes more.
fn filling(member: &str, n: usize) -> String {
    format!("{member}/{n} {}", "x".repeat(8200))
}

/// THE TEST'S PEN writes these parts of `member`'s file of the team, each
/// FULL: one line in the team's first channel fills it.
fn fill(world: &World, member: &str, team: &str, parts: std::ops::Range<usize>) {
    for n in parts {
        world.rewrite_part(member, team, n, |stored| {
            stored.entries.push(entry(
                &format!("{member}-{n}"),
                "general",
                minute(1) + n as u64,
                &filling(member, n),
                &[],
            ));
        });
    }
}

/// What the team's first channel says, as the page's call answers it: the
/// first word of each line ("<member>/<n>" of a line the pen wrote).
fn said(peer: &Peer, team: &str) -> BTreeSet<String> {
    peer.lines(team, "general")
        .into_iter()
        .filter_map(|line| line.text.split(' ').next().map(str::to_string))
        .filter(|word| !word.is_empty())
        .collect()
}

/// The first words of the lines the pen filled these parts of `member`'s file with.
fn filled(member: &str, parts: std::ops::Range<usize>) -> BTreeSet<String> {
    parts.map(|n| format!("{member}/{n}")).collect()
}

/// WHAT FILES WAS ASKED since the `from`th thing the world was asked, of
/// what is under `under` ("t/": the members' files of a team and their
/// folders; "f/": pictures), in order and with the team's id written T.
fn asked_of(world: &World, from: usize, team: &str, under: &str) -> Vec<String> {
    world
        .asked_since(from)
        .into_iter()
        .filter(|what| {
            ["ids ", "id ", "list ", "read ", "write "]
                .iter()
                .any(|kind| what.starts_with(kind))
        })
        .filter(|what| what.contains(&format!(" {under}")) || what.contains(&format!(":{under}")))
        .map(|what| what.replace(team, "T"))
        .collect()
}

/// The one question that asks for the id of each of these accounts' folder of the team.
fn folders(accounts: &[&str]) -> String {
    let places: Vec<String> = accounts
        .iter()
        .map(|account| format!("{account}:t/T"))
        .collect();
    format!("ids {}", places.join(" "))
}

/// WHAT THE DEVICE WAS ASKED of the table `table` since the `from`th thing
/// the world was asked: how often for a row by its key, and how often for
/// a page of the table.
fn device_asked(world: &World, from: usize, table: &str) -> (usize, usize) {
    let asked = world.asked_since(from);
    let count = |what: String| asked.iter().filter(|asked| **asked == what).count();
    (
        count(format!("get {table}")),
        count(format!("range {table}")),
    )
}

/// What the vaults were asked since the `from`th thing they were asked.
fn vault_since(world: &World, from: usize) -> Vec<String> {
    world.shared(|world| world.vault[from..].to_vec())
}

/// What a start cost, for the report: the requests made of Files and their
/// bytes, what the device was asked, and what the vault was.
fn measure(label: &str, world: &World, log: usize, traffic: usize, vault: usize) {
    world.shared(|world| {
        let traffic = &world.traffic[traffic..];
        let of = |method: &str| {
            let these: Vec<_> = traffic.iter().filter(|t| t.0 == method).collect();
            format!(
                "{method} x{} ({} bytes asked, {} answered)",
                these.len(),
                these.iter().map(|t| t.1).sum::<usize>(),
                these.iter().map(|t| t.2).sum::<usize>()
            )
        };
        // (What the device was asked, each kind of ask of each table with how often.)
        let mut device: std::collections::BTreeMap<&str, usize> = Default::default();
        for what in &world.log[log..] {
            if ["get ", "apply ", "range "]
                .iter()
                .any(|kind| what.starts_with(kind))
            {
                *device.entry(what.as_str()).or_default() += 1;
            }
        }
        eprintln!(
            "MEASURE {label}: Files {} requests, {} bytes asked, {} bytes answered: {}; {}; {}; {}; {}. \
             The device: {:?}. The vault: {:?}",
            traffic.len(),
            traffic.iter().map(|t| t.1).sum::<usize>(),
            traffic.iter().map(|t| t.2).sum::<usize>(),
            of("app_ids_of"),
            of("app_id_of"),
            of("app_folder"),
            of("app_folder_of"),
            format!("{}; {}", of("app_read"), of("app_read_of")),
            device,
            &world.vault[vault..],
        );
    });
}

/// A picture and no words.
fn a_picture() -> NewMessage {
    NewMessage {
        pictures: vec![NewPicture {
            name: "gate.png".to_string(),
            mime: "image/png".to_string(),
            width: 4,
            height: 3,
            bytes: vec![1, 2, 3],
        }],
        ..NewMessage::default()
    }
}

// --------------------------------------------------------------- a start

/// THE MEASURE'S SCENE: three members, forty full parts each.
#[test]
fn a_start_asks_one_question_where_everything_is_kept_and_reads_only_what_changed() {
    each(|cast| {
        let Scene {
            world, bobby, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        for member in members {
            fill(&world, member, &team, 0..40);
        }
        let everything: BTreeSet<String> = members
            .iter()
            .flat_map(|member| filled(member, 0..40))
            .collect();
        let marks = |world: &World| {
            world.shared(|world| (world.log.len(), world.traffic.len(), world.vault.len()))
        };

        // NOTHING KEPT: a device of the person's that never ran this app. The person's own folder is
        // asked about and read first (who the members are is in it), then the others' in one question;
        // each folder is listed, and each part that is listed is read: none is asked for that is not.
        let (log, traffic, vault) = marks(&world);
        let phone = world.device_named(cast.me, "phone");
        assert_eq!(said(&phone, &team), everything);
        let mut nothing_kept = vec![folders(&[cast.me]), format!("list {} t/T", cast.me)];
        nothing_kept.extend((0..40).map(|n| format!("read {} t/T/{n}", cast.me)));
        nothing_kept.push(folders(&[cast.bobby, cast.carol]));
        for member in [cast.bobby, cast.carol] {
            nothing_kept.push(format!("list {member} t/T"));
            nothing_kept.extend((0..40).map(|n| format!("read {member} t/T/{n}")));
        }
        assert_eq!(asked_of(&world, log, &team, "t/"), nothing_kept);
        // (The store is made now: its table is emptied, which is one page that finds nothing, and what
        // a store made now keeps is not asked for.)
        assert_eq!(device_asked(&world, log, "Kept"), (0, 1));
        // (The person's own record is opened by their vault, and a store is made on the device.)
        assert_eq!(
            vault_since(&world, vault),
            [format!("decap {}", cast.me), format!("seal {}", cast.me)]
        );
        measure("nothing kept", &world, log, traffic, vault);

        // EVERYTHING KEPT, NOTHING CHANGED: the plugin is started again there. ONE QUESTION, which
        // reads nothing: the three folders' ids. Nothing is listed and no part is read.
        drop(phone);
        let (log, traffic, vault) = marks(&world);
        let phone = world.device_named(cast.me, "phone");
        assert_eq!(said(&phone, &team), everything);
        assert_eq!(asked_of(&world, log, &team, "t/"), [folders(&members)]);
        // THE DEVICE IS ASKED FOR TWO PAGES of what it keeps of the members' files: 123 rows (forty
        // parts and the file's row for each of the three), a hundred a page. NO ROW IS ASKED FOR BY ITS
        // KEY: a row at a time, that is 123 asks.
        assert_eq!(device_asked(&world, log, "Kept"), (0, 2));
        // (ONE opening of the store by the vault, beside that of the person's own record.)
        assert_eq!(
            vault_since(&world, vault),
            [format!("decap {}", cast.me), format!("open {}", cast.me)]
        );
        measure(
            "everything kept, nothing changed",
            &world,
            log,
            traffic,
            vault,
        );

        // ONE NEW LINE: bobby writes while the person's plugin does not run (his forty parts are full:
        // it begins the next). His folder alone is listed, and the one part that is new is read.
        drop(phone);
        bobby.write(minute(100), &team, "general", says("One-more"));
        let (log, traffic, vault) = marks(&world);
        let phone = world.device_named(cast.me, "phone");
        let mut with_one_more = everything.clone();
        with_one_more.insert("One-more".to_string());
        assert_eq!(said(&phone, &team), with_one_more);
        assert_eq!(
            asked_of(&world, log, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/40", cast.bobby)
            ]
        );
        assert_eq!(device_asked(&world, log, "Kept"), (0, 2));
        measure("everything kept, one new line", &world, log, traffic, vault);
    });
}

/// TWO TEAMS: what the device keeps is read once for both.
#[test]
fn a_start_finds_every_teams_files_in_what_was_read_of_the_device_once() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team: garden,
        } = garden(cast);
        let orchard = bobby.create_team("Orchard");
        bobby.invite(&orchard, cast.me);
        assert_eq!(me.join(cast.bobby), orchard);
        fill(&world, cast.bobby, &garden, 0..2);
        fill(&world, cast.bobby, &orchard, 0..3);
        me.refresh(&garden);
        me.refresh(&orchard);

        // THE PLUGIN IS STARTED AGAIN: each team is asked about with one question, the first as the
        // second, and nothing is listed or read. (The second team's id is written U.)
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &garden), said(&me, &orchard)),
            (filled(cast.bobby, 0..2), filled(cast.bobby, 0..3))
        );
        let of_both: Vec<String> = asked_of(&world, asked, &garden, "t/")
            .into_iter()
            .map(|what| what.replace(&orchard, "U"))
            .collect();
        assert_eq!(
            of_both,
            [
                folders(&[cast.me, cast.bobby, cast.carol]),
                folders(&[cast.me, cast.bobby]).replace("t/T", "t/U")
            ]
        );
        // The device was asked for ONE page, which holds the rows of both teams.
        assert_eq!(device_asked(&world, asked, "Kept"), (0, 1));
    });
}

// ------------------------------------------- a kept part that changed

#[test]
fn a_full_part_its_owner_stored_again_is_read_again_and_no_other_part_is() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        fill(&world, cast.bobby, &team, 0..3);
        me.refresh(&team);
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..3));

        // BOBBY TOOK A LINE OUT OF A FULL PART (as `free_space` stores it again: closed, with less in it).
        world.rewrite_part(cast.bobby, &team, 1, |stored| {
            stored.entries.clear();
            stored.v = CLOSED;
        });
        let asked = world.asked();
        assert!(me.refresh(&team));
        // His folder's id is another, its list says which part: THAT ONE is read again, and no other.
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/1", cast.bobby)
            ]
        );
        let without: BTreeSet<String> = [0, 2]
            .iter()
            .map(|n| format!("{}/{n}", cast.bobby))
            .collect();
        assert_eq!(said(&me, &team), without);

        // THE DEVICE KEEPS THE PART AS IT IS NOW: started again, nothing is read, and the line is not back.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (without, vec![folders(&members)])
        );
    });
}

#[test]
fn a_full_part_that_is_listed_no_more_ends_the_file_there() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        fill(&world, cast.bobby, &team, 0..3);
        me.refresh(&team);
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..3));
        // THE SECOND PART IS GONE from bobby's files; the third is still there, and still held here.
        world.shared(|world| {
            world
                .files
                .remove(&(cast.bobby.to_string(), format!("t/{team}/1")))
        });
        assert!(me.refresh(&team));
        // A file is its parts 0, 1, 2… without a gap: it ends before the part that is not there.
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..1));
    });
}

// ------------------------------------------- what the person stored

#[test]
fn what_the_person_stored_is_not_taken_for_stored_because_the_folder_has_its_old_id_again() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        // (The person's own folder was looked at: its id is held, and kept on the device.)
        me.refresh(&team);
        let place = (cast.me.to_string(), format!("t/{team}/0"));
        let before = world.shared(|world| world.files[&place].clone());
        me.write(minute(1), &team, "general", says("Written"));
        assert_eq!(said(&me, &team), ["Written".to_string()].into());

        // THE NETWORK UNDID THE STORING: the person's files are as they were before it.
        world.shared(|world| world.store_file(&place.0, &place.1, before));
        // Started again, the folder has the id it had when the device last looked at it. What the plugin
        // stored since is NOT shown from the device for that: the folder is listed, and the part is read.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                BTreeSet::new(),
                vec![
                    folders(&members),
                    format!("list {} t/T", cast.me),
                    format!("read {} t/T/0", cast.me)
                ]
            )
        );
    });
}

#[test]
fn what_the_person_stored_is_not_held_for_stored_because_the_folder_has_its_old_id_again() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        me.refresh(&team);
        let place = (cast.me.to_string(), format!("t/{team}/0"));
        let before = world.shared(|world| world.files[&place].clone());
        me.write(minute(1), &team, "general", says("Written"));
        // THE NETWORK UNDID THE STORING, and the plugin runs on.
        world.shared(|world| world.store_file(&place.0, &place.1, before));
        // Looked at again, the folder has the id that was held before the storing. What the plugin
        // holds since is NOT taken for stored: the folder is listed, and the part is read.
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                BTreeSet::new(),
                vec![
                    folders(&members),
                    format!("list {} t/T", cast.me),
                    format!("read {} t/T/0", cast.me)
                ]
            )
        );
    });
}

#[test]
fn what_the_person_freed_is_not_held_for_freed_because_the_folder_has_its_old_id_again() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        me.write(minute(1), &team, "plans", says("Old"));
        me.set_history(minute(2), &team, "plans", 1);
        me.refresh(&team);
        let place = (cast.me.to_string(), format!("t/{team}/0"));
        let before = world.shared(|world| world.files[&place].clone());
        // Two days on the line is past the limit, and the person frees the space: the part is stored
        // again without it.
        me.clock(minute(2) + 2 * DAY_MS);
        let _: String = me.call("free_space", (team.clone(), "plans".to_string()));
        assert_ne!(world.shared(|world| world.files[&place].clone()), before);
        // THE NETWORK UNDID THAT STORING: looked at again, the folder is listed and the part is read.
        world.shared(|world| world.store_file(&place.0, &place.1, before));
        let asked = world.asked();
        me.refresh(&team);
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.me),
                format!("read {} t/T/0", cast.me)
            ]
        );
    });
}

#[test]
fn a_part_the_device_could_not_keep_is_read_again_at_the_next_start() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        bobby.write(minute(1), &team, "general", says("First"));
        me.refresh(&team);
        bobby.write(minute(2), &team, "general", says("Second"));
        // THE DEVICE TAKES NO WRITE NOW. What is read is shown all the same: nothing fails for it.
        me.on(|host| host.failing = Some((HOST, "table_apply")));
        assert!(me.refresh(&team));
        let both: BTreeSet<String> = ["First".to_string(), "Second".to_string()].into();
        assert_eq!(said(&me, &team), both);
        me.on(|host| host.failing = None);

        // STARTED AGAIN: the device still keeps bobby's part as it was BEFORE his second line, and it
        // does not say that it keeps the folder as it is now. So the folder is listed and the part read.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                both,
                vec![
                    folders(&members),
                    format!("list {} t/T", cast.bobby),
                    format!("read {} t/T/0", cast.bobby)
                ]
            )
        );
    });
}

/// A WRITE THE DEVICE DID NOT TAKE IS NOT MADE GOOD BY A LATER ONE IT TOOK.
#[test]
fn a_part_the_device_did_not_take_is_not_vouched_for_by_a_later_look_that_it_kept() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        bobby.write(minute(1), &team, "general", says("First"));
        me.refresh(&team);
        // BOBBY'S PART GOT A SECOND LINE AND IS CLOSED (the test's pen: a full part), and it is read
        // WHILE THE DEVICE TAKES NO WRITE: the device goes on keeping it as it was before.
        world.rewrite_part(cast.bobby, &team, 0, |stored| {
            stored
                .entries
                .push(entry("second", "general", minute(2), "Second", &[]));
            stored.v = CLOSED;
        });
        me.on(|host| host.failing = Some((HOST, "table_apply")));
        assert!(me.refresh(&team));
        me.on(|host| host.failing = None);

        // THE DEVICE TAKES WRITES AGAIN, and bobby's next part begins. The full part is held here as
        // it is stored, so it is not read again; the new one is read and kept, and the device is told
        // which parts go with the id the folder has now.
        world.rewrite_part(cast.bobby, &team, 1, |stored| {
            stored
                .entries
                .push(entry("third", "general", minute(3), "Third", &[]));
        });
        let asked = world.asked();
        assert!(me.refresh(&team));
        let all: BTreeSet<String> = ["First", "Second", "Third"].map(str::to_string).into();
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                all.clone(),
                vec![
                    folders(&members),
                    format!("list {} t/T", cast.bobby),
                    format!("read {} t/T/1", cast.bobby)
                ]
            )
        );

        // STARTED AGAIN. The folder has the id the device kept last, and the first part on the device
        // is still the one from before its second line. It is NOT shown for what bobby stores: it is
        // not the part the device was told of, so the folder is listed and the part is read. (The part
        // after it is the one the list names, by its id: it is shown from the device, and not read.)
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                all,
                vec![
                    folders(&members),
                    format!("list {} t/T", cast.bobby),
                    format!("read {} t/T/0", cast.bobby)
                ]
            )
        );
    });
}

/// A PART THE DEVICE NEVER TOOK IS NOT MADE GOOD BY A LATER ONE IT TOOK.
#[test]
fn a_part_the_device_never_took_ends_what_is_kept_there() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        fill(&world, cast.bobby, &team, 0..1);
        me.refresh(&team);
        // BOBBY'S SECOND PART IS READ WHILE THE DEVICE TAKES NO WRITE: it is not kept there.
        fill(&world, cast.bobby, &team, 1..2);
        me.on(|host| host.failing = Some((HOST, "table_apply")));
        assert!(me.refresh(&team));
        me.on(|host| host.failing = None);
        // The device takes writes again, and his third part is read and kept.
        fill(&world, cast.bobby, &team, 2..3);
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                filled(cast.bobby, 0..3),
                vec![
                    folders(&members),
                    format!("list {} t/T", cast.bobby),
                    format!("read {} t/T/2", cast.bobby)
                ]
            )
        );

        // STARTED AGAIN. The folder has the id the device kept last, and the device has the first part
        // and the third. What is kept ends before the part that is not there: the folder is listed, and
        // what follows the first part is read.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                filled(cast.bobby, 0..3),
                vec![
                    folders(&members),
                    format!("list {} t/T", cast.bobby),
                    format!("read {} t/T/1", cast.bobby),
                    format!("read {} t/T/2", cast.bobby)
                ]
            )
        );
    });
}

#[test]
fn a_writer_asks_for_the_id_of_the_part_it_adds_to_and_reads_it_only_where_that_is_another() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, "general", says("First"));
        let (id, read, write) = (
            format!("id {} t/T/0", cast.me),
            format!("read {} t/T/0", cast.me),
            format!("write {} t/T/0", cast.me),
        );
        // WRITTEN AGAIN: the id of the one part is asked for, which reads nothing. It is the held one.
        let asked = world.asked();
        me.write(minute(2), &team, "general", says("Second"));
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [id.clone(), write.clone()]
        );
        // ANOTHER DEVICE OF THE PERSON'S WROTE MEANWHILE (the test's pen): the id is another, the part
        // is read, and what was written there is not written over.
        world.rewrite_part(cast.me, &team, 0, |stored| {
            stored
                .entries
                .push(entry("elsewhere", "general", minute(3), "Elsewhere", &[]));
        });
        let asked = world.asked();
        me.write(minute(4), &team, "general", says("Third"));
        assert_eq!(asked_of(&world, asked, &team, "t/"), [id, read, write]);
        let all: BTreeSet<String> = ["First", "Second", "Elsewhere", "Third"]
            .map(str::to_string)
            .into();
        assert_eq!(said(&me, &team), all);
    });
}

#[test]
fn a_writer_to_one_teammate_asks_for_the_id_of_the_part_it_adds_to_and_does_not_read_what_it_stored(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let with_bobby = format!("@{}", cast.bobby);
        // What the person keeps for bobby alone: one part, in the person's own files.
        let place = format!("{} d/T/{}/0", cast.me, cast.bobby);
        let of_it = |from: usize| -> Vec<String> {
            asked_of(&world, from, &team, "d/")
                .into_iter()
                .filter(|what| what.ends_with(&place))
                .collect()
        };
        me.write(minute(1), &team, &with_bobby, says("First"));
        // WRITTEN AGAIN: the id of the one part is asked for, which reads nothing. It is the id of what
        // the plugin stored there, so the part is not read before it is written.
        let asked = world.asked();
        me.write(minute(2), &team, &with_bobby, says("Second"));
        assert_eq!(
            of_it(asked),
            [format!("id {place}"), format!("write {place}")]
        );
        let lines: Vec<String> = me
            .lines(&team, &with_bobby)
            .into_iter()
            .filter_map(|line| line.text.split(' ').next().map(str::to_string))
            .collect();
        assert_eq!(lines, ["First", "Second"]);
    });
}

// ----------------------------------------------- a part the person began

/// The person's own file of the team with its first part CLOSED (the
/// test's pen), looked at and kept: what they write next begins a part.
fn with_a_full_part_of_their_own(cast: &Cast) -> Scene {
    let scene = garden(cast);
    scene
        .world
        .rewrite_part(cast.me, &scene.team, 0, |stored| stored.v = CLOSED);
    scene.me.refresh(&scene.team);
    scene
}

#[test]
fn a_part_the_person_began_is_kept_and_is_not_read_at_the_next_start() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = with_a_full_part_of_their_own(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        me.write(minute(1), &team, "general", says("Written"));
        assert!(world.shared(|world| world
            .files
            .contains_key(&(cast.me.to_string(), format!("t/{team}/1")))));
        // STARTED AGAIN: the person's folder is listed (a storing answered no id for it), and the device
        // has both of its parts as they are listed. Nothing is read.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                ["Written".to_string()].into(),
                vec![folders(&members), format!("list {} t/T", cast.me)]
            )
        );
    });
}

#[test]
fn a_part_the_person_began_is_not_shown_once_the_network_undid_its_storing() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = with_a_full_part_of_their_own(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        me.write(minute(1), &team, "general", says("Written"));
        // THE NETWORK UNDID THE STORING: the part that began is not in the person's files, and their
        // folder has the id again that it had when the device last looked at it.
        let place = (cast.me.to_string(), format!("t/{team}/1"));
        assert!(world.shared(|world| world.files.remove(&place).is_some()));
        // Started again, the part is NOT shown from the device for that: the folder is listed, and the
        // part is not in the list.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (
                BTreeSet::new(),
                vec![folders(&members), format!("list {} t/T", cast.me)]
            )
        );
    });
}

// ------------------------------------------------------------- pictures

#[test]
fn a_picture_is_read_once_and_shown_from_the_device_while_its_owner_stores_it() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let sent = bobby.write(minute(1), &team, "general", a_picture());
        let file = sent.pictures[0].file.clone();
        me.refresh(&team);
        let (read, id) = (
            format!("read {} f/T/{file}", cast.bobby),
            format!("id {} f/T/{file}", cast.bobby),
        );
        // What the page is shown when it asks for the picture, and what Files is asked for it.
        let shown = |me: &Peer| {
            let asked = world.asked();
            let picture = me.picture(&team, cast.bobby, &file);
            (picture, asked_of(&world, asked, &team, "f/"))
        };
        // THE FIRST TIME it is read.
        assert_eq!(shown(&me), (Some(vec![1, 2, 3]), vec![read.clone()]));
        // FROM THEN ON it is shown from the device: its id is asked for, which reads nothing.
        assert_eq!(shown(&me), (Some(vec![1, 2, 3]), vec![id.clone()]));
        // (The plugin started again: the same.)
        let me = again(&world, me);
        assert_eq!(shown(&me), (Some(vec![1, 2, 3]), vec![id.clone()]));

        // ANOTHER FILE IS STORED THERE NOW: that one is read, shown, and kept in place of the first.
        world.put_picture(cast.bobby, &team, &file, &[4, 5, 6]);
        assert_eq!(
            shown(&me),
            (Some(vec![4, 5, 6]), vec![id.clone(), read.clone()])
        );
        assert_eq!(shown(&me), (Some(vec![4, 5, 6]), vec![id.clone()]));

        // ITS OWNER TOOK IT OUT: nothing is shown, and it is kept no longer (put back, it is read).
        let place = (cast.bobby.to_string(), format!("f/{team}/{file}"));
        world.shared(|world| world.files.remove(&place));
        assert_eq!(shown(&me), (None, vec![id.clone()]));
        world.put_picture(cast.bobby, &team, &file, &[4, 5, 6]);
        assert_eq!(shown(&me), (Some(vec![4, 5, 6]), vec![read.clone()]));

        // WHAT IS STORED THERE NOW IS NO PICTURE OF THIS TEAM (it does not open under the team's secret):
        // nothing is shown, and what was kept in its place is kept no longer, so that the next time
        // there is nothing to ask the id for.
        world.shared(|world| world.store_file(&place.0, &place.1, vec![7u8; 64]));
        assert_eq!(shown(&me), (None, vec![id, read.clone()]));
        assert_eq!(shown(&me), (None, vec![read]));
    });
}

// ------------------------------------------------- the store, opened once

#[test]
fn two_calls_that_need_the_store_at_a_start_have_it_opened_once() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let sent = bobby.write(minute(1), &team, "general", a_picture());
        let file = sent.pictures[0].file.clone();
        // (The store is made on the person's device.)
        me.refresh(&team);
        drop(me);

        // STARTED AGAIN, and two calls need the store while the vault has not answered its opening yet:
        // the page asks for a picture, and for the team to be read.
        let vault = world.shared(|world| world.vault.len());
        let me = world.device_with(cast.me, |host| host.park = Some((HOST, "app_open")));
        let picture = psio::to_pssz(&(team.clone(), cast.bobby.to_string(), file));
        let refresh = psio::to_pssz(&(team.clone(),));
        let answered = me.on(move |host| {
            let first = host.begin("picture", picture);
            let second = host.begin("refresh", refresh);
            // BOTH WAIT FOR THE ONE OPENING.
            let waiting = (
                host.answered(first).is_none(),
                host.answered(second).is_none(),
            );
            host.release();
            (
                waiting,
                host.answered(first).is_some_and(|answer| answer.is_ok()),
                host.answered(second).is_some_and(|answer| answer.is_ok()),
            )
        });
        assert_eq!(answered, ((true, true), true, true));
        // The vault opened the store ONCE (beside the person's own record).
        assert_eq!(
            vault_since(&world, vault),
            [format!("decap {}", cast.me), format!("open {}", cast.me)]
        );
    });
}

#[test]
fn a_picture_whose_message_its_owner_took_out_is_kept_no_longer() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let sent = bobby.write(minute(1), &team, "general", a_picture());
        let file = sent.pictures[0].file.clone();
        me.refresh(&team);
        assert_eq!(me.picture(&team, cast.bobby, &file), Some(vec![1, 2, 3]));
        // BOBBY TOOK THE MESSAGE OUT OF HIS FILE, and its picture out of his files.
        let place = (cast.bobby.to_string(), format!("f/{team}/{file}"));
        let stored = world.shared(|world| world.files.remove(&place).unwrap());
        world.rewrite(cast.bobby, &team, |stored| {
            stored.entries.retain(|entry| entry.pictures.is_empty())
        });
        assert!(me.refresh(&team));
        // NOTHING NAMES IT ANY MORE, and it is on this device no more: put back by the test's pen, it is
        // READ, not shown from the device.
        world.shared(|world| world.store_file(&place.0, &place.1, stored));
        let asked = world.asked();
        assert_eq!(me.picture(&team, cast.bobby, &file), Some(vec![1, 2, 3]));
        assert_eq!(
            asked_of(&world, asked, &team, "f/"),
            [format!("read {} f/T/{file}", cast.bobby)]
        );
    });
}

#[test]
fn a_picture_the_person_took_out_of_their_own_files_is_kept_no_longer() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let sent = me.write(minute(1), &team, "plans", a_picture());
        let file = sent.pictures[0].file.clone();
        assert_eq!(me.picture(&team, cast.me, &file), Some(vec![1, 2, 3]));
        let place = (cast.me.to_string(), format!("f/{team}/{file}"));
        let stored = world.shared(|world| world.files[&place].clone());
        // Two days on, the message is past the limit; the person frees the space.
        me.set_history(minute(2), &team, "plans", 1);
        me.clock(minute(2) + 2 * DAY_MS);
        let _: String = me.call("free_space", (team.clone(), "plans".to_string()));
        assert!(world.shared(|world| !world.files.contains_key(&place)));
        // IT IS ON THIS DEVICE NO MORE: put back by the test's pen, it is READ, not shown from the device.
        world.shared(|world| world.store_file(&place.0, &place.1, stored));
        let asked = world.asked();
        assert_eq!(me.picture(&team, cast.me, &file), Some(vec![1, 2, 3]));
        assert_eq!(
            asked_of(&world, asked, &team, "f/"),
            [format!("read {} f/T/{file}", cast.me)]
        );
    });
}

#[test]
fn a_store_that_was_being_opened_when_another_account_signed_in_is_not_that_accounts() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        // (The store is made on the person's device.)
        me.refresh(&team);
        drop(me);
        let vault = world.shared(|world| world.vault.len());
        let me = world.device_with(cast.me, |host| host.park = Some((HOST, "app_open")));
        let refresh = psio::to_pssz(&(team.clone(),));
        me.on(move |host| {
            host.begin("refresh", refresh);
        });
        // CAROL'S APP IS STARTED ON THE DEVICE while the vault has not yet answered the opening of the
        // person's store: an instance of her own, as a host makes one for each account. A store of HER OWN
        // is made for her; then the vault answers the opening that was the person's. (The vault's log says
        // each thing where it was asked for, not where it was answered.)
        let hers = world.device_named(cast.carol, cast.me);
        hers.refresh(&team);
        me.on(|host| host.release());
        assert_eq!(
            vault_since(&world, vault),
            [
                format!("decap {}", cast.me),
                format!("open {}", cast.me),
                format!("decap {}", cast.carol),
                format!("seal {}", cast.carol)
            ]
        );
        // WHAT SHE READS FROM HERE ON IS KEPT IN HER STORE, not in the one that was opened last: the
        // plugin started again for her on this device, her vault opens her store and all of it is found.
        bobby.write(minute(1), &team, "general", says("Morning"));
        assert!(hers.refresh(&team));
        drop(hers);
        drop(me);
        let asked = world.asked();
        let hers = world.device_named(cast.carol, cast.me);
        assert_eq!(
            (said(&hers, &team), asked_of(&world, asked, &team, "t/")),
            (["Morning".to_string()].into(), vec![folders(&members)])
        );
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn a_store_that_was_being_opened_when_another_account_signed_in_to_the_instance_is_not_held_for_it()
{
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        // (The store is made on the person's device.)
        me.refresh(&team);
        drop(me);
        let vault = world.shared(|world| world.vault.len());
        let me = world.device_with(cast.me, |host| host.park = Some((HOST, "app_open")));
        let refresh = psio::to_pssz(&(team.clone(),));
        let carol = cast.carol;
        me.on(move |host| {
            host.begin("refresh", refresh);
            // CAROL SIGNS IN TO THIS INSTANCE while the vault has not yet answered the opening of the
            // person's store. HER vault is asked at once. (The host gives her the tables of the account it
            // was started for; the secret there is not hers to open, so the store is started over.) Then
            // the vault answers the opening that was the person's.
            host.sign_in(carol);
            host.release();
        });
        assert_eq!(
            vault_since(&world, vault),
            [
                format!("decap {}", cast.me),
                format!("open {}", cast.me),
                format!("decap {}", cast.carol),
                format!("open {}", cast.carol),
                format!("seal {}", cast.carol)
            ]
        );
        // WHAT WAS OPENED FOR THE PERSON IS NOT HELD FOR HER: what she reads from here on is kept under the
        // secret that is on the device. She signs out and in again, her vault opens the store, and all of
        // it is found: one question, nothing read.
        bobby.write(minute(1), &team, "general", says("Morning"));
        assert!(me.refresh(&team));
        me.on(|host| host.sign_in(""));
        let asked = world.asked();
        me.on(move |host| host.sign_in(carol));
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (["Morning".to_string()].into(), vec![folders(&members)])
        );
    });
}

#[test]
fn a_store_that_cannot_be_opened_just_now_is_done_without_and_nothing_of_it_is_lost() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        fill(&world, cast.bobby, &team, 0..2);
        me.refresh(&team);
        let rows = |world: &World| world.kept_on(cast.me, cast.me)["Kept"].clone();
        let before = rows(&world);

        // STARTED AGAIN, AND THE STORE CANNOT BE OPENED JUST NOW: the host fails the vault's opening of
        // it (the person's own record is opened as ever).
        drop(me);
        let asked = world.asked();
        let me = world.device_with(cast.me, |host| host.failing = Some((HOST, "app_open")));
        // NOTHING FAILS FOR IT: the team is read from the files, as on a device that keeps nothing…
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..2));
        let reads = asked_of(&world, asked, &team, "t/")
            .iter()
            .filter(|what| what.starts_with("read "))
            .count();
        assert_eq!(reads, 3, "the person's one part and bobby's two");
        // …AND NOTHING OF WHAT IS KEPT IS LOST: the store is not started over for it.
        assert_eq!(rows(&world), before);

        // The plugin started again, and the store opens: what is kept is found, and nothing is read.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (filled(cast.bobby, 0..2), vec![folders(&members)])
        );
    });
}

#[test]
fn a_device_that_does_not_give_its_table_just_now_is_done_without_and_is_kept_on_all_the_same() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        fill(&world, cast.bobby, &team, 0..2);
        me.refresh(&team);

        // STARTED AGAIN, AND THE DEVICE DOES NOT GIVE ITS TABLE JUST NOW: the host fails every page that
        // is asked for (the store's secret is read and opened as ever).
        drop(me);
        let asked = world.asked();
        let me = world.device_with(cast.me, |host| host.failing = Some((HOST, "table_range")));
        // NOTHING FAILS FOR IT: the team is read from the files, as on a device that keeps nothing…
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..2));
        let reads = asked_of(&world, asked, &team, "t/")
            .iter()
            .filter(|what| what.starts_with("read "))
            .count();
        assert_eq!(reads, 3, "the person's one part and bobby's two");
        // …AND THE STORE IS OPEN ALL THE SAME: what is read from here on is kept. Bobby writes, and it
        // is read; the plugin started again on a device that gives its table, nothing is read.
        bobby.write(minute(100), &team, "general", says("One-more"));
        assert!(me.refresh(&team));
        let asked = world.asked();
        let me = again(&world, me);
        let mut with_one_more = filled(cast.bobby, 0..2);
        with_one_more.insert("One-more".to_string());
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (with_one_more, vec![folders(&members)])
        );
    });
}

// ------------------------------------------------- whose what is kept is

#[test]
fn another_account_on_the_device_has_a_store_of_its_own_and_the_first_finds_theirs_again() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        fill(&world, cast.bobby, &team, 0..3);
        me.refresh(&team);
        drop(me);
        let (first, second) = (cast.me, cast.carol);

        // CAROL'S APP IS STARTED ON THE PERSON'S DEVICE: an instance of her own, as a host makes one for each
        // account. Her vault makes a store of her own there; nothing of the person's opens for her, and
        // bobby's parts are read from his files for her.
        let (asked, vault) = (world.asked(), world.shared(|world| world.vault.len()));
        let hers = world.device_named(second, first);
        assert_eq!(said(&hers, &team), filled(cast.bobby, 0..3));
        let reads = |asked: usize| {
            asked_of(&world, asked, &team, "t/")
                .iter()
                .filter(|what| what.starts_with(&format!("read {} ", cast.bobby)))
                .count()
        };
        assert_eq!(
            (vault_since(&world, vault), reads(asked)),
            (vec![format!("decap {second}"), format!("seal {second}")], 3)
        );

        // THE PERSON'S APP IS STARTED AGAIN THERE: their vault opens their store (hers is another), and what
        // it keeps is found: one question, nothing read.
        drop(hers);
        let (asked, vault) = (world.asked(), world.shared(|world| world.vault.len()));
        let me = world.device(first);
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..3));
        assert_eq!(
            (
                vault_since(&world, vault),
                asked_of(&world, asked, &team, "t/")
            ),
            (
                vec![format!("decap {first}"), format!("open {first}")],
                vec![folders(&members)]
            )
        );
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn an_account_that_signs_in_to_a_live_instance_is_not_served_by_the_store_that_was_open() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        fill(&world, cast.bobby, &team, 0..3);
        me.refresh(&team);
        // CAROL SIGNS IN TO THIS INSTANCE. The store that is open was opened by the person's vault and went
        // with the person: HER vault is asked. (The host gives her the tables of the account it was started
        // for; the secret there is not hers to open, so the store is started over.)
        let vault = world.shared(|world| world.vault.len());
        let carol = cast.carol;
        me.on(move |host| host.sign_in(carol));
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..3));
        assert_eq!(
            vault_since(&world, vault),
            [
                format!("decap {carol}"),
                format!("open {carol}"),
                format!("seal {carol}")
            ]
        );
    });
}

#[test]
fn a_store_that_opens_no_more_is_started_over_and_nothing_of_it_is_left() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        fill(&world, cast.bobby, &team, 0..3);
        let sent = bobby.write(minute(100), &team, "plans", a_picture());
        let file = sent.pictures[0].file.clone();
        me.refresh(&team);
        assert_eq!(me.picture(&team, cast.bobby, &file), Some(vec![1, 2, 3]));
        // (The person has read `plans`: three lines wait in the first channel.)
        assert!(me.mark_read(&team, "plans", &sent.id));
        assert_eq!(waits(&me, &team), [("general".to_string(), 3)]);
        // (The rows of the three tables: the members' files, the pictures, how far the person read.)
        let rows = |world: &World| -> BTreeSet<(String, Vec<u8>)> {
            world
                .kept_on(cast.me, cast.me)
                .into_iter()
                .filter(|(table, _)| table == "Kept" || table == "Pictures" || table == "Marks")
                .flat_map(|(table, rows)| rows.into_keys().map(move |key| (table.clone(), key)))
                .collect()
        };
        let before = rows(&world);
        assert_eq!(
            before
                .iter()
                .filter(|(table, _)| table == "Pictures")
                .count(),
            1
        );
        assert_eq!(
            before.iter().filter(|(table, _)| table == "Marks").count(),
            1
        );
        assert!(before.len() > 2);

        // THE ACCOUNT'S KEY CHANGED: what its vault sealed for this app opens no more.
        world.shared(|world| *world.generation.entry(cast.me.to_string()).or_default() += 1);
        let vault = world.shared(|world| world.vault.len());
        let me = again(&world, me);
        // Everything is read from the files, as on a device that keeps nothing…
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..3));
        assert_eq!(
            vault_since(&world, vault),
            [
                format!("decap {}", cast.me),
                format!("open {}", cast.me),
                format!("seal {}", cast.me)
            ]
        );
        // …and NO ROW OF THE OLD STORE IS LEFT on the device, of the members' files, of the pictures
        // or of how far the person read: what is there was kept since.
        let after = rows(&world);
        assert!(!after.is_empty());
        assert_eq!(
            before.intersection(&after).count(),
            0,
            "rows of the store that opens no more"
        );
        // HOW FAR THE PERSON HAD READ WENT WITH IT (it was nowhere else): what they had read waits again.
        assert_eq!(
            waits(&me, &team),
            [("general".to_string(), 3), ("plans".to_string(), 1)]
        );
        // (The picture is READ when it is shown again, not shown from the device.)
        let asked = world.asked();
        assert_eq!(me.picture(&team, cast.bobby, &file), Some(vec![1, 2, 3]));
        assert_eq!(
            asked_of(&world, asked, &team, "f/"),
            [format!("read {} f/T/{file}", cast.bobby)]
        );
    });
}

#[test]
fn what_is_kept_says_nothing_in_the_clear() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let sent = bobby.write(minute(1), &team, "general", a_picture());
        let file = sent.pictures[0].file.clone();
        me.refresh(&team);
        assert_eq!(me.picture(&team, cast.bobby, &file), Some(vec![1, 2, 3]));

        // WHAT WHOEVER HAS THE DEVICE READS in the table of what is kept: not the team, not an account,
        // not the picture's name, not the team's secret, and not a stretch of what is stored in the
        // members' files (which anybody can read there: it would say whose files this account reads).
        let secret = world.secret_of(cast.me, &team);
        let (part, picture) = world.shared(|world| {
            let stored = |path: String| world.files[&(cast.bobby.to_string(), path)][..48].to_vec();
            (
                stored(format!("t/{team}/0")),
                stored(format!("f/{team}/{file}")),
            )
        });
        let clear: [&[u8]; 8] = [
            team.as_bytes(),
            cast.me.as_bytes(),
            cast.bobby.as_bytes(),
            cast.carol.as_bytes(),
            file.as_bytes(),
            &secret,
            &part,
            &picture,
        ];
        let tables = world.kept_on(cast.me, cast.me);
        // (The person's part and bobby's and a row for each of the two files; and the picture, which is
        // in the table of the pictures and not among the rows a start reads.)
        let (kept, pictures) = (&tables["Kept"], &tables["Pictures"]);
        assert_eq!((kept.len(), pictures.len()), (4, 1));
        let within =
            |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|window| window == needle);
        for (key, value) in kept.iter().chain(pictures) {
            for (n, needle) in clear.iter().enumerate() {
                assert!(
                    !within(key, needle) && !within(value, needle),
                    "a row says in the clear what it must not (the {n}th of them)"
                );
            }
        }
    });
}

// ------------------------------------------------ an account Files refuses

#[test]
fn one_account_that_files_refuses_is_that_accounts_failure_alone() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        // CAROL'S FILE NAMES A MEMBER WHOSE NAME FILES TAKES FOR NO ACCOUNT'S (who a team's members are is
        // its members' word; the test's pen writes it). Files refuses a question whole for one such place.
        const ZED: &str = "zed-not-one";
        world.rewrite(cast.carol, &team, |stored| {
            stored.members.push(ZED.to_string())
        });
        world.shared(|world| world.refused.insert(ZED.to_string()));
        me.refresh(&team);
        assert_eq!(me.team(&team).unread_from, [ZED]);

        // From here on that member is asked about with everybody else, and THE ONE QUESTION IS REFUSED.
        // Each is then asked about alone: the others are read, and what bobby wrote meanwhile is found.
        bobby.write(minute(1), &team, "general", says("Still-here"));
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(said(&me, &team), ["Still-here".to_string()].into());
        assert_eq!(me.team(&team).unread_from, [ZED]);
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&[cast.me, cast.bobby, cast.carol, ZED]),
                format!("id {} t/T", cast.me),
                format!("id {} t/T", cast.bobby),
                format!("id {} t/T", cast.carol),
                format!("id {ZED} t/T"),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/0", cast.bobby)
            ]
        );

        // FILES TAKES THE NAME FOR AN ACCOUNT'S AFTER ALL, one with no folder of the team: nobody is
        // named, and THE LOOK FINDS NOTHING CHANGED (of whom nothing was held, nothing is found).
        world.shared(|world| world.refused.remove(ZED));
        assert!(!me.refresh(&team));
        assert!(me.team(&team).unread_from.is_empty());
    });
}

#[test]
fn a_member_who_could_not_be_asked_about_keeps_what_is_held_of_them() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        bobby.write(minute(1), &team, "general", says("Morning"));
        me.refresh(&team);
        // FILES TAKES BOBBY'S NAME FOR NO ACCOUNT'S JUST NOW (the test's pen says so).
        world.shared(|world| world.refused.insert(cast.bobby.to_string()));
        me.refresh(&team);
        assert_eq!(me.team(&team).unread_from, [cast.bobby]);
        // What was read of him is still shown…
        assert_eq!(said(&me, &team), ["Morning".to_string()].into());
        // …AND STILL HELD WITH HIS FOLDER'S ID: asked about again, the one question says that nothing
        // changed, and nothing is listed.
        world.shared(|world| world.refused.remove(cast.bobby));
        let asked = world.asked();
        me.refresh(&team);
        assert_eq!(asked_of(&world, asked, &team, "t/"), [folders(&members)]);
        assert!(me.team(&team).unread_from.is_empty());
    });
}

#[test]
fn what_is_kept_of_a_member_who_cannot_be_asked_about_at_a_start_is_shown_with_the_notice_until_files_answers(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        fill(&world, cast.bobby, &team, 0..2);
        me.refresh(&team);
        // THE PLUGIN IS STARTED AGAIN WHILE FILES TAKES BOBBY'S NAME FOR NO ACCOUNT'S (the test's pen
        // says so): he could not be asked about.
        world.shared(|world| world.refused.insert(cast.bobby.to_string()));
        let me = again(&world, me);
        // WHAT THE DEVICE KEPT OF HIM IS SHOWN, AND HE IS NAMED: it is shown as what was kept, which may
        // lack what he wrote since, and not as what Files said.
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..2));
        assert_eq!(me.team(&team).unread_from, [cast.bobby]);
        // FILES ANSWERS AGAIN: what the device kept of him when the store was opened is still held
        // (the one question says that nothing changed, nothing is listed and no part is read), and the
        // device is not asked again.
        world.shared(|world| world.refused.remove(cast.bobby));
        let asked = world.asked();
        me.refresh(&team);
        assert_eq!(asked_of(&world, asked, &team, "t/"), [folders(&members)]);
        assert_eq!(device_asked(&world, asked, "Kept"), (0, 0));
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..2));
        assert!(me.team(&team).unread_from.is_empty());
    });
}

// ------------------------------------------- what is no part of a file

#[test]
fn what_is_in_a_members_folder_and_is_no_part_is_not_read() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        fill(&world, cast.bobby, &team, 0..1);
        me.refresh(&team);
        // What Files is asked when the team is looked at again.
        let look = || {
            let asked = world.asked();
            me.refresh(&team);
            asked_of(&world, asked, &team, "t/")
        };
        let listed = vec![folders(&members), format!("list {} t/T", cast.bobby)];
        // A FILE WHOSE NAME IS NOT A PART'S NUMBER AS IT IS WRITTEN ("01" is not part 1): the folder is
        // listed for it (its id is another), and nothing is read.
        let odd = (cast.bobby.to_string(), format!("t/{team}/01"));
        world.shared(|world| world.store_file(&odd.0, &odd.1, vec![1, 2, 3]));
        assert_eq!(look(), listed);
        // A FOLDER NAMED AS THE NEXT PART IS: no part either.
        world.shared(|world| {
            world.files.remove(&odd);
            world.store_file(&odd.0, &format!("t/{team}/1/x"), vec![1, 2, 3])
        });
        assert_eq!(look(), listed);
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..1));
    });
}

// ------------------------------------------- accounts, by their numbers

#[test]
fn a_member_is_one_account_under_either_of_its_texts_and_members_are_in_the_order_of_their_numbers()
{
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // A fourth member whose name is a hashed one: it has two texts.
        const ELEANOR: &str = "eleanor-longacre-99-1742";
        assert!(numbered(ELEANOR).starts_with('#'));
        // THE PERSON'S OWN FILE NAMES HER BY THE TEXT OF HER NUMBER, bobby's by her name; and bobby's
        // names the person and carol by the texts of their numbers too. (No plugin of this app writes
        // that text: the test's pen does.)
        world.rewrite(cast.me, &team, |stored| {
            stored.members.push(numbered(ELEANOR))
        });
        world.rewrite(cast.bobby, &team, |stored| {
            stored.members.push(ELEANOR.to_string());
            stored.members.push(numbered(cast.me));
            stored.members.push(numbered(cast.carol));
            // (And a text that names no account: it is no member.)
            stored.members.push("NOT AN ACCOUNT".to_string());
        });
        me.refresh(&team);
        let said = me.team(&team);
        // EACH ACCOUNT ONCE, under its name, IN THE ORDER OF THE NUMBERS; and the person is not their
        // own teammate under either text.
        let mut members = vec![cast.me, cast.bobby, cast.carol, ELEANOR];
        members.sort_by_key(|account| number(account));
        let others: Vec<&str> = members
            .iter()
            .copied()
            .filter(|account| *account != cast.me)
            .collect();
        assert_eq!(
            (
                said.people
                    .iter()
                    .map(|person| person.account.as_str())
                    .collect::<Vec<_>>(),
                said.direct.iter().map(String::as_str).collect::<Vec<_>>()
            ),
            (members, others)
        );
    });
}

// ------------------------------- what one teammate wrote to another alone

/// The conversation with a teammate alone, as a view names it.
fn alone(account: &str) -> String {
    format!("@{account}")
}

/// As many words as a message has at most, the first of them `word`.
fn long(word: &str) -> NewMessage {
    says(&format!("{word} {}", "x".repeat(MAX_TEXT - word.len() - 1)))
}

/// `from` WRITES TO `to` ALONE UNTIL THE FILE THEY KEEP FOR THEM HAS A
/// SECOND PART: its first part is full, and what was written last began
/// the next. The first word of each line written, in order.
fn two_parts_for(world: &World, from: &Peer, team: &str, to: &str) -> Vec<String> {
    let second = (from.user.clone(), format!("d/{team}/{to}/1"));
    let mut written = Vec::new();
    while !world.shared(|world| world.files.contains_key(&second)) {
        assert!(written.len() < 8, "no part was ever full");
        let word = format!("Long-{}", written.len());
        let at = minute(1 + written.len() as u64);
        from.write(at, team, &alone(to), long(&word));
        written.push(word);
    }
    written
}

/// The first word of each line of the person's conversation with `with`
/// alone, as the page's call answers it.
fn said_alone(peer: &Peer, team: &str, with: &str) -> Vec<String> {
    peer.lines(team, &alone(with))
        .into_iter()
        .filter_map(|line| line.text.split(' ').next().map(str::to_string))
        .collect()
}

/// What waits for the person in each conversation of the team, as the page's call answers it.
fn waiting(peer: &Peer, team: &str) -> BTreeSet<(String, u32)> {
    peer.unread(team)
        .into_iter()
        .map(|unread| (unread.conversation, unread.count))
        .collect()
}

/// THE ONE QUESTION that asks for the ids of the folders of the person's
/// conversations with these teammates alone: of each, the person's folder
/// for the teammate, then the teammate's for the person.
fn conversations(me: &str, peers: &[&str]) -> String {
    let places: Vec<String> = peers
        .iter()
        .flat_map(|peer| [format!("{me}:d/T/{peer}"), format!("{peer}:d/T/{me}")])
        .collect();
    format!("ids {}", places.join(" "))
}

/// THE ONE QUESTION A START ASKS of the person's conversations with their
/// teammates alone: every teammate's, in the order of their accounts'
/// numbers.
fn every_conversation(cast: &Cast) -> String {
    let mut peers = [cast.bobby, cast.carol];
    peers.sort_by_key(|account| number(account));
    conversations(cast.me, &peers)
}

/// THE MEASURE'S SCENE for what is written to one alone: two
/// conversations, which are four files of five parts.
#[test]
fn a_start_asks_one_question_for_every_conversation_with_one_teammate_and_reads_only_what_changed()
{
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let carol = world.device(cast.carol);
        // BOBBY WROTE TO THE PERSON ALONE until the file he keeps for them had a second part; carol wrote
        // to them once; and the person wrote to each of the two.
        let from_bobby = two_parts_for(&world, &bobby, &team, cast.me);
        carol.write(minute(20), &team, &alone(cast.me), says("From-carol"));
        me.write(minute(21), &team, &alone(cast.bobby), says("To-bobby"));
        me.write(minute(22), &team, &alone(cast.carol), says("To-carol"));
        let mut with_bobby = from_bobby.clone();
        with_bobby.push("To-bobby".to_string());
        let with_carol = ["From-carol", "To-carol"].map(str::to_string).to_vec();
        let both = |device: &Peer| {
            (
                said_alone(device, &team, cast.bobby),
                said_alone(device, &team, cast.carol),
            )
        };
        let waits = |of_bobby: usize| -> BTreeSet<(String, u32)> {
            [(alone(cast.bobby), of_bobby as u32), (alone(cast.carol), 1)].into()
        };
        // (The teammates are asked about in the order of their accounts' numbers.)
        let mut peers = [cast.bobby, cast.carol];
        peers.sort_by_key(|account| number(account));
        let question = conversations(cast.me, &peers);
        let theirs = format!("{} d/T/{}", cast.bobby, cast.me);
        let marks = |world: &World| {
            world.shared(|world| (world.log.len(), world.traffic.len(), world.vault.len()))
        };
        // (What the vault is asked at a start: for the person's own record, for the store on the
        // device, and then ONCE FOR EACH FILE that is opened, however many parts it has.)
        let vault_asked = |store: &str| {
            let mut asked = vec![format!("decap {}", cast.me), format!("{store} {}", cast.me)];
            asked.extend(vec![format!("decap {}", cast.me); 4]);
            asked
        };

        // NOTHING KEPT: a device of the person's that never ran this app. ONE QUESTION for the four
        // folders; each is listed, and each part that is listed is read.
        let (log, traffic, vault) = marks(&world);
        let phone = world.device_named(cast.me, "phone");
        let waited = waiting(&phone, &team);
        measure("alone, nothing kept", &world, log, traffic, vault);
        assert_eq!(waited, waits(from_bobby.len()));
        assert_eq!(both(&phone), (with_bobby.clone(), with_carol.clone()));
        let mut nothing_kept = vec![question.clone()];
        for peer in peers {
            let (mine, theirs) = (
                format!("{} d/T/{peer}", cast.me),
                format!("{peer} d/T/{}", cast.me),
            );
            nothing_kept.extend([
                format!("list {mine}"),
                format!("read {mine}/0"),
                format!("list {theirs}"),
                format!("read {theirs}/0"),
            ]);
            if peer == cast.bobby {
                nothing_kept.push(format!("read {theirs}/1"));
            }
        }
        assert_eq!(asked_of(&world, log, &team, "d/"), nothing_kept);
        assert_eq!(vault_since(&world, vault), vault_asked("seal"));

        // EVERYTHING KEPT, NOTHING CHANGED: the plugin is started again there. ONE QUESTION, which reads
        // nothing: the four folders' ids. Nothing is listed and no part is read; what waits for the
        // person is counted from what the device kept.
        drop(phone);
        let (log, traffic, vault) = marks(&world);
        let phone = world.device_named(cast.me, "phone");
        let waited = waiting(&phone, &team);
        measure(
            "alone, everything kept, nothing changed",
            &world,
            log,
            traffic,
            vault,
        );
        assert_eq!(waited, waits(from_bobby.len()));
        assert_eq!(both(&phone), (with_bobby.clone(), with_carol.clone()));
        assert_eq!(asked_of(&world, log, &team, "d/"), [question.clone()]);
        // (The device is asked for what it keeps once: one page holds the rows of the team's files and
        // of the four. No row is asked for by its key.)
        assert_eq!(device_asked(&world, log, "Kept"), (0, 1));
        assert_eq!(vault_since(&world, vault), vault_asked("open"));

        // ONE NEW LINE: bobby writes to the person while their plugin does not run (his second part is
        // not full: the line goes into it). His folder for them alone is listed, and THE ONE PART THAT
        // CHANGED is read: not the full one before it.
        drop(phone);
        bobby.write(minute(30), &team, &alone(cast.me), says("One-more"));
        let (log, traffic, vault) = marks(&world);
        let phone = world.device_named(cast.me, "phone");
        let waited = waiting(&phone, &team);
        measure(
            "alone, everything kept, one new line",
            &world,
            log,
            traffic,
            vault,
        );
        with_bobby.push("One-more".to_string());
        assert_eq!(waited, waits(from_bobby.len() + 1));
        assert_eq!(both(&phone), (with_bobby, with_carol));
        assert_eq!(
            asked_of(&world, log, &team, "d/"),
            [
                question,
                format!("list {theirs}"),
                format!("read {theirs}/1")
            ]
        );
        // (The part that is read again is of a file whose secret the vault gave for a kept part.)
        assert_eq!(vault_since(&world, vault), vault_asked("open"));
    });
}

#[test]
fn a_full_part_written_to_the_person_alone_and_stored_again_is_read_again_and_no_other_part_is() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let from_bobby = two_parts_for(&world, &bobby, &team, cast.me);
        assert_eq!(said_alone(&me, &team, cast.bobby), from_bobby);

        // BOBBY TOOK HIS FIRST LINE OUT OF THE FULL PART (as `free_space` stores it again: closed, with
        // less in it; the test's pen).
        world.rewrite_direct_part(cast.bobby, cast.me, &team, 0, |stored| {
            stored.entries.remove(0);
            stored.v = CLOSED;
        });
        let theirs = format!("{} d/T/{}", cast.bobby, cast.me);
        let asked = world.asked();
        assert!(me.refresh(&team));
        // ONE QUESTION, for the conversation that is open and for carol's, which is not. His folder's id
        // is another, its list says which part: THAT ONE is read again, and no other.
        assert_eq!(
            asked_of(&world, asked, &team, "d/"),
            [
                conversations(cast.me, &[cast.bobby, cast.carol]),
                format!("list {theirs}"),
                format!("read {theirs}/0")
            ]
        );
        assert_eq!(said_alone(&me, &team, cast.bobby), &from_bobby[1..]);

        // THE DEVICE KEEPS THE PART AS IT IS NOW: started again, nothing is read, and the line is not back.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (
                said_alone(&me, &team, cast.bobby),
                asked_of(&world, asked, &team, "d/")
            ),
            (from_bobby[1..].to_vec(), vec![every_conversation(cast)])
        );
    });
}

#[test]
fn what_the_person_wrote_to_one_teammate_is_kept_and_is_not_read_at_the_next_start() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), says("Written"));
        let question = every_conversation(cast);
        // STARTED AGAIN: the person's folder for bobby is listed (a storing answered no id for it), and
        // the device has its part as it is listed. Nothing is read.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (
                said_alone(&me, &team, cast.bobby),
                asked_of(&world, asked, &team, "d/")
            ),
            (
                vec!["Written".to_string()],
                vec![
                    question.clone(),
                    format!("list {} d/T/{}", cast.me, cast.bobby)
                ]
            )
        );
        // AND AGAIN: the folder has the id it had when it was listed. The one question, and no more.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (
                said_alone(&me, &team, cast.bobby),
                asked_of(&world, asked, &team, "d/")
            ),
            (vec!["Written".to_string()], vec![question])
        );
    });
}

#[test]
fn a_writer_to_one_teammate_adds_to_the_part_the_device_kept_and_reads_nothing_at_a_start() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let place = format!("{} d/T/{}/0", cast.me, cast.bobby);
        me.write(minute(1), &team, &alone(cast.bobby), says("First"));
        // STARTED AGAIN, AND WRITTEN AGAIN before the conversation was looked at: the one part is found
        // in what the device kept. Its id is asked for, which reads nothing, and it is the kept one's:
        // the part is not read before it is written.
        let me = again(&world, me);
        let asked = world.asked();
        me.write(minute(2), &team, &alone(cast.bobby), says("Second"));
        let of_it: Vec<String> = asked_of(&world, asked, &team, "d/")
            .into_iter()
            .filter(|what| what.ends_with(&place))
            .collect();
        assert_eq!(of_it, [format!("id {place}"), format!("write {place}")]);
        assert_eq!(said_alone(&me, &team, cast.bobby), ["First", "Second"]);
    });
}

#[test]
fn what_is_kept_of_what_was_written_to_one_alone_says_nothing_in_the_clear() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, &alone(cast.me), says("Between-us"));
        me.write(minute(2), &team, &alone(cast.bobby), says("And-back"));
        me.refresh(&team);
        assert_eq!(
            said_alone(&me, &team, cast.bobby),
            ["Between-us", "And-back"]
        );

        // WHAT WHOEVER HAS THE DEVICE READS in the table of what is kept: not the team, not an account,
        // and not a stretch of either file as it is stored (which anybody can read in its owner's files:
        // it would say who this account writes with alone).
        let (theirs, mine) = world.shared(|world| {
            let stored = |from: &str, to: &str| {
                world.files[&(from.to_string(), format!("d/{team}/{to}/0"))].clone()
            };
            (stored(cast.bobby, cast.me), stored(cast.me, cast.bobby))
        });
        let clear: [&[u8]; 8] = [
            team.as_bytes(),
            cast.me.as_bytes(),
            cast.bobby.as_bytes(),
            cast.carol.as_bytes(),
            &theirs[..48],
            &theirs[theirs.len() - 48..],
            &mine[..48],
            &mine[mine.len() - 48..],
        ];
        let tables = world.kept_on(cast.me, cast.me);
        let kept = &tables["Kept"];
        // (The person's part of their file of the team and that file's row; and of each of the two
        // files of the conversation, its part and its row.)
        assert_eq!(kept.len(), 6);
        let within =
            |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|window| window == needle);
        for (key, value) in kept {
            for (n, needle) in clear.iter().enumerate() {
                assert!(
                    !within(key, needle) && !within(value, needle),
                    "a row says in the clear what it must not (the {n}th of them)"
                );
            }
        }
    });
}

// -------------------------- a conversation that cannot be asked about

#[test]
fn a_conversation_that_cannot_be_asked_about_keeps_what_is_held_of_it_and_its_teammate_is_named() {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        // The person looks: the conversation with each teammate is held from here on (carol's with
        // nothing in it).
        me.refresh(&team);
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello"]);
        assert!(me.team(&team).unread_from.is_empty());

        // NOTHING UNDER d/ CAN BE ASKED ABOUT JUST NOW (the network, say; the test's pen says so), and
        // bobby writes meanwhile. THE LOOK DOES NOT FAIL, and finds nothing new. What is held of the
        // conversation is still shown, AND BOTH TEAMMATES ARE NAMED, in the order of their accounts'
        // numbers: what is shown of either conversation (of carol's: nothing) may lack what they wrote.
        me.on(|host| host.fail_under = Some("d/"));
        bobby.write(minute(2), &team, &alone(cast.me), says("Unseen"));
        assert!(!me.refresh(&team));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello"]);
        let mut both = [cast.bobby, cast.carol];
        both.sort_by_key(|account| number(account));
        assert_eq!(me.team(&team).unread_from, both);

        // FILES ANSWERS AGAIN: what he wrote is found, and nobody is named.
        me.on(|host| host.fail_under = None);
        assert!(me.refresh(&team));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "Unseen"]);
        assert!(me.team(&team).unread_from.is_empty());
    });
}

#[test]
fn what_the_device_keeps_of_a_conversation_that_cannot_be_asked_about_at_a_start_is_shown_as_behind(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let mut from_bobby = two_parts_for(&world, &bobby, &team, cast.me);
        assert_eq!(said_alone(&me, &team, cast.bobby), from_bobby);

        // THE PLUGIN IS STARTED AGAIN WHILE NOTHING UNDER d/ CAN BE ASKED ABOUT (the test's pen says
        // so). WHAT THE DEVICE KEPT OF THE CONVERSATION IS SHOWN, and bobby is named: it is shown as
        // what was kept, which may lack what he wrote, and not as what Files said. Carol is not named:
        // nothing is kept of a conversation with her, so nothing of hers is shown that could be behind.
        drop(me);
        let me = world.device_with(cast.me, |host| host.fail_under = Some("d/"));
        assert_eq!(said_alone(&me, &team, cast.bobby), from_bobby);
        assert_eq!(me.team(&team).unread_from, [cast.bobby]);

        // FILES ANSWERS AGAIN, and bobby wrote meanwhile. Nobody is named; and what was kept is what the
        // look builds on: his folder is listed and THE ONE PART THAT CHANGED is read, not the full one.
        bobby.write(minute(30), &team, &alone(cast.me), says("One-more"));
        me.on(|host| host.fail_under = None);
        let theirs = format!("{} d/T/{}", cast.bobby, cast.me);
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            asked_of(&world, asked, &team, "d/"),
            [
                conversations(cast.me, &[cast.bobby, cast.carol]),
                format!("list {theirs}"),
                format!("read {theirs}/1")
            ]
        );
        from_bobby.push("One-more".to_string());
        assert_eq!(said_alone(&me, &team, cast.bobby), from_bobby);
        assert!(me.team(&team).unread_from.is_empty());
    });
}

// --------------- what the person stored for one teammate, and its folder

#[test]
fn what_the_person_wrote_to_one_teammate_is_not_taken_for_stored_because_the_folder_has_its_old_id_again(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), says("First"));
        // (The person's folder for bobby was looked at: its id is held, and kept on the device.)
        me.refresh(&team);
        let place = (cast.me.to_string(), format!("d/{team}/{}/0", cast.bobby));
        let before = world.shared(|world| world.files[&place].clone());
        me.write(minute(2), &team, &alone(cast.bobby), says("Second"));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["First", "Second"]);

        // THE NETWORK UNDID THE STORING: the person's files are as they were before it.
        world.shared(|world| world.store_file(&place.0, &place.1, before));
        // Started again, the folder has the id it had when the device last looked at it. What the plugin
        // stored since is NOT shown from the device for that: the folder is listed, and the part is read.
        let mine = format!("{} d/T/{}", cast.me, cast.bobby);
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (
                said_alone(&me, &team, cast.bobby),
                asked_of(&world, asked, &team, "d/")
            ),
            (
                vec!["First".to_string()],
                vec![
                    every_conversation(cast),
                    format!("list {mine}"),
                    format!("read {mine}/0")
                ]
            )
        );
    });
}

#[test]
fn what_the_person_wrote_to_one_teammate_is_not_held_for_stored_because_the_folder_has_its_old_id_again(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), says("First"));
        me.refresh(&team);
        let place = (cast.me.to_string(), format!("d/{team}/{}/0", cast.bobby));
        let before = world.shared(|world| world.files[&place].clone());
        me.write(minute(2), &team, &alone(cast.bobby), says("Second"));
        // THE NETWORK UNDID THE STORING, and the plugin runs on.
        world.shared(|world| world.store_file(&place.0, &place.1, before));
        // Looked at again, the folder has the id that was held before the storing. What the plugin holds
        // since is NOT taken for stored: the folder is listed, and the part is read.
        let mine = format!("{} d/T/{}", cast.me, cast.bobby);
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            (
                said_alone(&me, &team, cast.bobby),
                asked_of(&world, asked, &team, "d/")
            ),
            (
                vec!["First".to_string()],
                vec![
                    conversations(cast.me, &[cast.bobby, cast.carol]),
                    format!("list {mine}"),
                    format!("read {mine}/0")
                ]
            )
        );
    });
}

#[test]
fn what_the_person_freed_of_what_they_wrote_to_one_teammate_is_not_held_for_freed_because_the_folder_has_its_old_id_again(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), says("Old"));
        me.set_history(minute(2), &team, &alone(cast.bobby), 1);
        me.refresh(&team);
        let place = (cast.me.to_string(), format!("d/{team}/{}/0", cast.bobby));
        let before = world.shared(|world| world.files[&place].clone());
        // Two days on the line is past the limit, and the person frees the space: the part is stored
        // again without it.
        me.clock(minute(2) + 2 * DAY_MS);
        let _: String = me.call("free_space", (team.clone(), alone(cast.bobby)));
        assert_ne!(world.shared(|world| world.files[&place].clone()), before);
        // THE NETWORK UNDID THAT STORING: looked at again, the folder is listed and the part is read.
        world.shared(|world| world.store_file(&place.0, &place.1, before));
        let mine = format!("{} d/T/{}", cast.me, cast.bobby);
        let asked = world.asked();
        me.refresh(&team);
        assert_eq!(
            asked_of(&world, asked, &team, "d/"),
            [
                conversations(cast.me, &[cast.bobby, cast.carol]),
                format!("list {mine}"),
                format!("read {mine}/0")
            ]
        );
    });
}

#[test]
fn a_part_of_what_was_written_to_the_person_alone_that_is_not_listed_is_not_asked_for() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        // HIS ONE PART IS FULL (closed; the test's pen): a part may follow a full one.
        world.rewrite_direct_part(cast.bobby, cast.me, &team, 0, |stored| stored.v = CLOSED);
        let theirs = format!("{} d/T/{}", cast.bobby, cast.me);
        let asked = world.asked();
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello"]);
        // His folder is listed, and its list has no second part: none is asked for.
        assert_eq!(
            asked_of(&world, asked, &team, "d/"),
            [
                conversations(cast.me, &[cast.bobby]),
                format!("list {theirs}"),
                format!("read {theirs}/0")
            ]
        );
    });
}

// --------------- what is held of a conversation changes while it is read

#[test]
fn a_look_that_was_under_way_when_the_person_wrote_to_one_teammate_does_not_put_back_what_was_held_before(
) {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        me.write(minute(2), &team, &alone(cast.bobby), says("First"));
        me.refresh(&team);
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "First"]);
        bobby.write(minute(3), &team, &alone(cast.me), says("More"));

        // A LOOK IS UNDER WAY: it asked about the conversation's folders, and the listing of bobby's is
        // not answered yet. THE PERSON WRITES TO HIM MEANWHILE; then the listing is answered.
        me.clock(minute(4));
        let refresh = psio::to_pssz(&(team.clone(),));
        let send = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("Second")));
        let (look, sent) = me.on(move |host| {
            host.park = Some(("ipfs", "app_folder_of"));
            let look = host.begin("refresh", refresh);
            let sent = host.begin("send", send);
            let sent = host.answered(sent).is_some_and(|sent| sent.is_ok());
            host.release();
            (host.answered(look), sent)
        });
        assert!(sent);
        // WHAT THE LOOK WAS TOLD IS NOT APPLIED: what is held of the conversation was changed while it
        // read, and it would put back what the person's file held before they wrote. THE LOOK READS THE
        // CONVERSATION AGAIN, from its question on: what the person wrote is shown, and what bobby wrote.
        assert_eq!(look, Some(Ok(psio::to_pssz(&true))));
        assert_eq!(
            said_alone(&me, &team, cast.bobby),
            ["Hello", "First", "More", "Second"]
        );
        // (Nothing is left for the next look to find.)
        assert!(!me.refresh(&team));
    });
}

#[test]
fn what_a_look_was_told_of_a_conversation_before_the_person_wrote_in_it_is_asked_again() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let carol = world.device(cast.carol);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        // (The person looks: both conversations are held, carol's with nothing in it.)
        me.refresh(&team);
        bobby.write(minute(2), &team, &alone(cast.me), says("More"));
        carol.write(minute(2), &team, &alone(cast.me), says("From-carol"));

        // A LOOK ASKS ABOUT BOTH CONVERSATIONS IN ONE QUESTION (of the one with carol: the person has no
        // folder for her, and hers for the person is another than is held), and is held back at the
        // listing of bobby's folder. (The device's clock is set before it begins: a call that is held
        // back while the clock is moved on is one that took that long.)
        me.clock(minute(3));
        let refresh = psio::to_pssz(&(team.clone(),));
        let look = me.on(move |host| {
            host.park = Some(("ipfs", "app_folder_of"));
            host.begin("refresh", refresh)
        });
        // MEANWHILE THE PERSON WRITES THEIR FIRST WORDS TO CAROL.
        me.write(minute(3), &team, &alone(cast.carol), says("To-carol"));
        // THE LOOK GOES ON. What it was told of the conversation with carol is older than what is held
        // of it (it says the person has no folder for her): IT IS NOT USED AT ALL. Nothing is listed or
        // read by it; the question is asked again for that conversation by itself, and the conversation
        // is read ONCE, by what that says: the person's folder is listed (a storing leaves its id not
        // known; the part there is the one held), carol's is listed and her part is read.
        let asked = world.asked();
        let look = me.on(move |host| {
            host.release();
            host.answered(look)
        });
        assert_eq!(look, Some(Ok(psio::to_pssz(&true))));
        let of_carols: Vec<String> = asked_of(&world, asked, &team, "d/")
            .into_iter()
            .filter(|what| what.contains(cast.carol))
            .collect();
        assert_eq!(
            of_carols,
            [
                conversations(cast.me, &[cast.carol]),
                format!("list {} d/T/{}", cast.me, cast.carol),
                format!("list {} d/T/{}", cast.carol, cast.me),
                format!("read {} d/T/{}/0", cast.carol, cast.me),
            ]
        );
        assert_eq!(
            said_alone(&me, &team, cast.carol),
            ["From-carol", "To-carol"]
        );
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "More"]);
    });
}

#[test]
fn the_persons_first_words_to_one_teammate_that_the_network_undid_are_shown_no_more() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), says("First"));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["First"]);
        // THE NETWORK UNDID THE STORING: the person has no folder for bobby any more.
        let place = (cast.me.to_string(), format!("d/{team}/{}/0", cast.bobby));
        assert!(world.shared(|world| world.files.remove(&place)).is_some());
        // Looked at again, Files says that there is no such folder: nothing of that file is held any
        // longer, and what the person wrote is shown no more.
        assert!(me.refresh(&team));
        assert!(said_alone(&me, &team, cast.bobby).is_empty());
        // (Nor is it shown from the device at the next start.)
        let me = again(&world, me);
        assert!(said_alone(&me, &team, cast.bobby).is_empty());
    });
}

#[test]
fn what_a_look_was_told_of_a_conversation_before_another_read_of_it_ended_is_asked_again() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let carol = world.device(cast.carol);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        // (The conversation with bobby is open on this page; the one with carol is not.)
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello"]);
        bobby.write(minute(2), &team, &alone(cast.me), says("More"));

        // A LOOK ASKS ABOUT BOTH CONVERSATIONS IN ONE QUESTION (carol has written nothing: she has no
        // folder for the person), and is held back at the listing of bobby's folder.
        me.clock(minute(3));
        let refresh = psio::to_pssz(&(team.clone(),));
        let look = me.on(move |host| {
            host.park = Some(("ipfs", "app_folder_of"));
            host.begin("refresh", refresh)
        });
        // MEANWHILE carol writes to the person, and the page opens the conversation with her: it is read
        // by itself, and what she wrote is held.
        carol.write(minute(3), &team, &alone(cast.me), says("From-carol"));
        assert_eq!(said_alone(&me, &team, cast.carol), ["From-carol"]);
        // THE LOOK GOES ON. What it was told of the conversation with carol is older than what is held
        // of it (it says she has no folder): it is not used, which would take away what she wrote, and
        // the question is asked again for that conversation by itself.
        let asked = world.asked();
        let look = me.on(move |host| {
            host.release();
            host.answered(look)
        });
        assert_eq!(look, Some(Ok(psio::to_pssz(&true))));
        assert_eq!(said_alone(&me, &team, cast.carol), ["From-carol"]);
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "More"]);
        let again: Vec<String> = asked_of(&world, asked, &team, "d/")
            .into_iter()
            .filter(|what| what.starts_with("ids "))
            .collect();
        assert_eq!(again, [conversations(cast.me, &[cast.carol])]);
    });
}

#[test]
fn a_look_whose_rows_were_being_written_when_the_person_wrote_does_not_put_back_what_was_held_before(
) {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        me.write(minute(2), &team, &alone(cast.bobby), says("First"));
        me.refresh(&team);
        bobby.write(minute(3), &team, &alone(cast.me), says("More"));

        // A LOOK HAS READ WHAT BOBBY WROTE and is held back while it writes the file's row to the device
        // (its second writing there: the first is the part it read). THE PERSON WRITES TO HIM MEANWHILE.
        me.clock(minute(4));
        let refresh = psio::to_pssz(&(team.clone(),));
        let send = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("Second")));
        let (look, sent) = me.on(move |host| {
            host.park = Some((HOST, "table_apply"));
            host.park_skip = 1;
            let look = host.begin("refresh", refresh);
            let sent = host.begin("send", send);
            let sent = host.answered(sent).is_some_and(|sent| sent.is_ok());
            host.release();
            (host.answered(look), sent)
        });
        assert!(sent);
        // WHAT THE LOOK HELD READY IS NOT APPLIED (it is what the person's file held before they wrote):
        // it reads the conversation again, and both what the person wrote and what bobby wrote is shown.
        assert_eq!(look, Some(Ok(psio::to_pssz(&true))));
        assert_eq!(
            said_alone(&me, &team, cast.bobby),
            ["Hello", "First", "More", "Second"]
        );
        assert!(!me.refresh(&team));
    });
}

#[test]
fn a_look_that_listed_after_the_person_stored_says_nothing_on_the_device_of_the_id_the_folder_had_before(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), says("First"));
        let place = (cast.me.to_string(), format!("d/{team}/{}/0", cast.bobby));
        let before = world.shared(|world| world.files[&place].clone());

        // THE PLUGIN IS STARTED AGAIN. Its look at the conversations has asked for their folders' ids and
        // is held back BEFORE IT LISTS the person's folder for bobby: at the vault's opening of what the
        // device kept of that file (the vault's second opening at a start: the first is of the person's
        // own record).
        drop(me);
        let me = world.device_with(cast.me, |host| {
            host.park = Some((HOST, "app_decap"));
            host.park_skip = 1;
        });
        // THE PERSON WRITES TO BOBBY MEANWHILE: the part is stored again with a second line in it.
        let send = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("Second")));
        let sent = me.on(move |host| {
            let sent = host.begin("send", send);
            host.answered(sent).is_some_and(|sent| sent.is_ok())
        });
        assert!(sent);
        assert_ne!(world.shared(|world| world.files[&place].clone()), before);
        // THE LOOK GOES ON: it lists the folder as it is AFTER that storing, and was told the id the
        // folder had BEFORE it. (It would read the conversation again; but from here on Files answers no
        // question for ids, so nothing it reads after this writes anything about that file.)
        me.on(|host| {
            host.fail_ids = true;
            host.release();
        });
        drop(me);
        // THE NETWORK UNDID THE STORING: the folder has the id it had before again.
        world.shared(|world| world.store_file(&place.0, &place.1, before));
        // Started again, what the person stored and the network undid is NOT shown from the device for
        // that id: the look said nothing on the device of an id that was older than what it listed.
        let me = world.device(cast.me);
        assert_eq!(said_alone(&me, &team, cast.bobby), ["First"]);
    });
}

#[test]
fn a_conversation_whose_question_was_not_answered_when_the_person_wrote_in_it_keeps_what_they_wrote(
) {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        // (The team is held; of the conversation with bobby nothing is yet.)
        assert!(said_alone(&me, &team, cast.carol).is_empty());

        // THE PAGE OPENS THE CONVERSATION WITH BOBBY. Its question (the ids of its two folders) is not
        // answered yet; its answer will say what was so when it was asked: the person has no folder for
        // bobby. THE PERSON WRITES THEIR FIRST WORDS TO HIM MEANWHILE.
        me.clock(minute(2));
        let lines = psio::to_pssz(&(team.clone(), alone(cast.bobby)));
        let send = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("First")));
        let (opened, sent) = me.on(move |host| {
            host.park = Some(("ipfs", "app_ids_of"));
            let opened = host.begin("lines", lines);
            let sent = host.begin("send", send);
            let sent = host.answered(sent).is_some_and(|sent| sent.is_ok());
            host.release();
            (host.answered(opened).is_some(), sent)
        });
        assert!(sent);
        assert!(opened);
        // THE ANSWER IS OLDER THAN WHAT IS HELD and is not applied: it would say that the person's file is
        // not there, and take away what they wrote. Both are shown once the conversation is read.
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "First"]);
    });
}

#[test]
fn what_a_member_wrote_while_they_could_not_be_asked_about_is_read_on_from_what_the_device_kept() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        fill(&world, cast.bobby, &team, 0..2);
        me.refresh(&team);
        // THE PLUGIN IS STARTED AGAIN WHILE FILES TAKES BOBBY'S NAME FOR NO ACCOUNT'S (the test's pen
        // says so), and what the device kept of him is shown. He writes meanwhile (a third part).
        world.shared(|world| world.refused.insert(cast.bobby.to_string()));
        let me = again(&world, me);
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..2));
        fill(&world, cast.bobby, &team, 2..3);
        // A LOOK WHILE HE CANNOT BE ASKED ABOUT does not fail and finds nothing: what was kept is still
        // shown, and he is still named.
        assert!(!me.refresh(&team));
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..2));
        assert_eq!(me.team(&team).unread_from, [cast.bobby]);
        // FILES ANSWERS AGAIN. What was kept is what the look builds on: his folder is listed and THE ONE
        // PART THAT IS NEW is read (the two that were kept are the listed ones). Nobody is named.
        world.shared(|world| world.refused.remove(cast.bobby));
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/2", cast.bobby)
            ]
        );
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..3));
        assert!(me.team(&team).unread_from.is_empty());
    });
}

// ------------------------------------------------ how far the person read (0612 point 2)

/// What waits for the person, as sets of (conversation, count).
fn waits(peer: &Peer, team: &str) -> Vec<(String, u32)> {
    waiting(peer, team).into_iter().collect()
}

#[test]
fn how_far_the_person_read_is_kept_sealed_and_says_nothing_in_the_clear() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let morning = bobby.write(minute(1), &team, "general", says("Morning"));
        let psst = bobby.write(minute(2), &team, &alone(cast.me), says("Psst"));
        me.refresh(&team);
        assert_eq!(
            waits(&me, &team),
            [(alone(cast.bobby), 1), ("general".to_string(), 1)]
        );
        assert!(me.mark_read(&team, "general", &morning.id));
        assert!(me.mark_read(&team, &alone(cast.bobby), &psst.id));
        assert_eq!(waits(&me, &team), []);

        // WHAT WHOEVER HAS THE DEVICE READS OF IT: the plugin's tables are the store's own (its sealed
        // secret, the members' files, the pictures) and one of how far the person read, WITH A ROW FOR
        // EACH CONVERSATION THEY READ IN. No row says the team, an account by name or by number, or the
        // channel.
        let tables = world.kept_on(cast.me, cast.me);
        let names: Vec<&str> = tables
            .iter()
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(names, ["DeviceStoreSecret", "Kept", "Marks"]);
        let marks = &tables["Marks"];
        assert_eq!(marks.len(), 2);
        let (my_number, bobbys) = (
            number(cast.me).to_le_bytes(),
            number(cast.bobby).to_le_bytes(),
        );
        let clear: [&[u8]; 6] = [
            team.as_bytes(),
            cast.me.as_bytes(),
            cast.bobby.as_bytes(),
            b"general",
            &my_number,
            &bobbys,
        ];
        let within =
            |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|window| window == needle);
        for (key, value) in marks {
            for (n, needle) in clear.iter().enumerate() {
                assert!(
                    !within(key, needle) && !within(value, needle),
                    "a row says in the clear what it must not (the {n}th of them)"
                );
            }
        }

        // THE PLUGIN IS STARTED AGAIN: how far the person read is found on the device. Nothing waits.
        let me = again(&world, me);
        assert_eq!(waits(&me, &team), []);
        // (And what is written after it does.)
        bobby.write(minute(3), &team, &alone(cast.me), says("Still-there?"));
        assert!(me.refresh(&team));
        assert_eq!(waits(&me, &team), [(alone(cast.bobby), 1)]);
    });
}

#[test]
fn a_channel_read_in_one_team_is_not_read_in_another_team_that_has_a_channel_of_that_id() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        // A SECOND TEAM of the same two; each team's first channel has the same id.
        let orchard = me.create_team("Orchard");
        me.invite(&orchard, cast.bobby);
        assert_eq!(bobby.join(cast.me), orchard);
        // (The one that will be read is the LATER: how far a channel was read is a time for each author,
        // and the same author wrote in both.)
        bobby.write(minute(1), &orchard, "general", says("In-the-orchard"));
        let here = bobby.write(minute(2), &team, "general", says("In-the-garden"));
        me.refresh(&team);
        me.refresh(&orchard);
        assert_eq!(waits(&me, &team), [("general".to_string(), 1)]);
        assert_eq!(waits(&me, &orchard), [("general".to_string(), 1)]);

        // THE PERSON READS THE ONE: the other still waits, now and after a start.
        assert!(me.mark_read(&team, "general", &here.id));
        assert_eq!(waits(&me, &team), []);
        assert_eq!(waits(&me, &orchard), [("general".to_string(), 1)]);
        let me = again(&world, me);
        assert_eq!(waits(&me, &team), []);
        assert_eq!(waits(&me, &orchard), [("general".to_string(), 1)]);
    });
}

#[test]
fn a_conversation_with_one_teammate_that_was_read_is_not_read_with_another() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let carol = world.device(cast.carol);
        // (At the same minute: how far a conversation was read is a time for each author.)
        let from_bobby = bobby.write(minute(1), &team, &alone(cast.me), says("From-bobby"));
        let from_carol = carol.write(minute(1), &team, &alone(cast.me), says("From-carol"));
        me.refresh(&team);
        assert!(me.mark_read(&team, &alone(cast.bobby), &from_bobby.id));
        assert_eq!(waits(&me, &team), [(alone(cast.carol), 1)]);
        let me = again(&world, me);
        assert_eq!(waits(&me, &team), [(alone(cast.carol), 1)]);
        // EACH CONVERSATION'S READING IS A ROW OF ITS OWN on the device. (What waits cannot tell: a
        // reading is a time for each author, and the two conversations have no author in common but the
        // person. The rows can.)
        assert!(me.mark_read(&team, &alone(cast.carol), &from_carol.id));
        assert_eq!(waits(&me, &team), []);
        assert_eq!(world.kept_on(cast.me, cast.me)["Marks"].len(), 2);
    });
}

#[test]
fn where_the_devices_store_does_not_open_how_far_the_person_read_is_a_failure_and_not_a_guess() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let morning = bobby.write(minute(1), &team, "general", says("Morning"));
        me.refresh(&team);
        assert!(me.mark_read(&team, "general", &morning.id));
        let later = bobby.write(minute(2), &team, "general", says("Later"));
        drop(me);

        // AT THIS START THE DEVICE GIVES NOTHING: the store's sealed secret cannot be read from it.
        let me = world.device_with(cast.me, |host| host.failing = Some((HOST, "table_get")));
        // The team is read from its members' files all the same…
        assert_eq!(
            said(&me, &team),
            BTreeSet::from(["Morning".to_string(), "Later".to_string()])
        );
        // …but HOW FAR THE PERSON READ IS ONLY ON THE DEVICE. It is not said that both messages wait (as
        // if nothing had been read), nor that none does: the question fails, and so does saying that
        // more was read.
        let unread: Result<Vec<teams_client_plugin::api::Unread>, String> =
            me.try_call("unread", (team.clone(),));
        assert!(unread.is_err(), "{unread:?}");
        let marked: Result<bool, String> = me.try_call(
            "mark_read",
            (team.clone(), "general".to_string(), later.id.clone()),
        );
        assert!(marked.is_err(), "{marked:?}");

        // THE DEVICE ANSWERS AGAIN, and the person asks: one message waits, the one written since.
        me.on(|host| host.failing = None);
        assert_eq!(waits(&me, &team), [("general".to_string(), 1)]);
        assert!(me.mark_read(&team, "general", &later.id));
        assert_eq!(waits(&me, &team), []);
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn how_far_one_account_read_is_not_written_into_the_tables_of_another_that_signed_in_meanwhile() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let morning = bobby.write(minute(1), &team, "general", says("Morning"));
        me.refresh(&team);
        assert_eq!(waits(&me, &team), [("general".to_string(), 1)]);
        let carol = cast.carol;

        // THE PERSON HAS SEEN IT. The device's answer to "how far did they read" is not there yet…
        let seen = psio::to_pssz(&(team.clone(), "general".to_string(), morning.id.clone()));
        let marked = me.on(move |host| {
            host.park = Some((HOST, "table_get"));
            host.begin("mark_read", seen)
        });
        // …WHEN CAROL SIGNS IN TO THE INSTANCE; then it arrives. (Whose tables it reaches, the host says.)
        let asked = world.asked();
        let marked = me.on(move |host| {
            host.sign_in(carol);
            host.release();
            host.answered(marked)
        });
        // THE PERSON'S READING IS NOT WRITTEN: their call fails, and nothing is written.
        assert!(matches!(marked, Some(Err(_))), "{marked:?}");
        let since = world.asked_since(asked);
        assert!(!since.contains(&"apply Marks".to_string()), "{since:?}");
    });
}

#[test]
fn what_is_at_the_place_of_a_conversations_reading_and_opens_no_more_holds_nothing_and_is_written_over(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let morning = bobby.write(minute(1), &team, "general", says("Morning"));
        me.refresh(&team);
        assert!(me.mark_read(&team, "general", &morning.id));
        drop(me);

        // THE ROW IS CHANGED ON THE DEVICE (a byte of it): it opens no more.
        world.shared(|world| {
            let marks = world
                .tables_of(cast.me, cast.me)
                .tables
                .get_mut("Marks")
                .unwrap();
            assert_eq!(marks.len(), 1);
            for row in marks.values_mut() {
                let last = row.len() - 1;
                row[last] ^= 1;
            }
        });
        // Started again: IT IS NOBODY'S WORD. Nothing is known to be read (the message waits again), and
        // nothing fails.
        let me = world.device(cast.me);
        assert_eq!(waits(&me, &team), [("general".to_string(), 1)]);
        // THE PERSON READS IT AGAIN: the row is written over, and is found at the next start.
        assert!(me.mark_read(&team, "general", &morning.id));
        let me = again(&world, me);
        assert_eq!(waits(&me, &team), []);
        assert_eq!(world.kept_on(cast.me, cast.me)["Marks"].len(), 1);
    });
}

#[test]
fn whose_file_failed_and_whose_conversation_did_are_named_in_one_list_by_number() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        // (The person looks: the conversation with each teammate is held from here on.)
        me.refresh(&team);
        assert!(me.team(&team).unread_from.is_empty());

        // THE TEAMMATE WITH THE LARGER NUMBER CANNOT BE ASKED ABOUT AT ALL (Files takes that name for no
        // account's: their file of the team fails), AND NOTHING UNDER d/ CAN BE ASKED ABOUT (so the
        // other teammate's conversation fails too; the test's pen says both).
        let mut both = [cast.bobby, cast.carol];
        both.sort_by_key(|account| number(account));
        world.shared(|world| world.refused.insert(both[1].to_string()));
        me.on(|host| host.fail_under = Some("d/"));
        me.refresh(&team);
        // ONE LIST, IN THE ORDER OF THE NUMBERS, each once: whose file failed is not put before whose
        // conversation did.
        assert_eq!(me.team(&team).unread_from, both);
    });
}

// ------------- a folder is held under the id that came with its list

/// What `account` stores under `under` of its folder of this app as it is
/// now, each file with its bytes: for the test's pen to put back.
fn stored_under(world: &World, account: &str, under: &str) -> Vec<(String, Vec<u8>)> {
    world.shared(|world| {
        world
            .files
            .iter()
            .filter(|((who, path), _)| who == account && path.starts_with(under))
            .map(|((_, path), bytes)| (path.clone(), bytes.clone()))
            .collect()
    })
}

/// THE TEST'S PEN makes what `account` stores under `under` WHAT IT WAS
/// when `then` was taken, byte for byte (the network undid a storing, or
/// one that it undid arrives after all): every id there is the one it was
/// then, the folder's too.
fn put_back(world: &World, account: &str, under: &str, then: &[(String, Vec<u8>)]) {
    world.shared(|world| {
        world
            .files
            .retain(|(who, path), _| !(who == account && path.starts_with(under)));
        for (path, bytes) in then {
            world.store_file(account, path, bytes.clone());
        }
    });
}

/// A look of the person's begins, and the first request of `method` that
/// it makes of Files after `skip` of them is not answered yet (its answer
/// says what is so NOW): the look's number.
fn look_held_at(me: &Peer, team: &str, method: &'static str, skip: usize) -> u64 {
    let refresh = psio::to_pssz(&(team.to_string(),));
    me.on(move |host| {
        host.park = Some(("ipfs", method));
        host.park_skip = skip;
        host.begin("refresh", refresh)
    })
}

/// The look goes on: what was held back is answered as it would have been
/// then. Whether the look found anything changed.
fn look_goes_on(me: &Peer, look: u64) -> bool {
    let answer = me.on(move |host| {
        host.release();
        host.answered(look)
    });
    let answer = answer.expect("the look ended").expect("the look read");
    psio::from_pssz::<bool>(&answer).unwrap()
}

#[test]
fn what_a_member_stored_between_a_looks_question_and_its_list_and_the_network_undid_is_shown_no_more(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        let under = format!("t/{team}/");
        me.refresh(&team);
        bobby.write(minute(1), &team, "general", says("One"));
        let one = stored_under(&world, cast.bobby, &under);

        // A LOOK ASKS FOR THE FOLDERS' IDS, and the question is not answered yet: its answer says the id
        // bobby's folder has NOW. BOBBY WRITES A SECOND LINE MEANWHILE. Then the question is answered, and
        // the look lists his folder as it is AFTER that storing.
        me.clock(minute(2));
        let look = look_held_at(&me, &team, "app_ids_of", 0);
        bobby.write(minute(2), &team, "general", says("Two"));
        assert!(look_goes_on(&me, look));
        assert_eq!(
            said(&me, &team),
            ["One".to_string(), "Two".to_string()].into()
        );

        // THE NETWORK UNDID BOBBY'S SECOND STORING: his folder has the id again that the look's question
        // was answered with.
        put_back(&world, cast.bobby, &under, &one);
        // LOOKED AT AGAIN, WHAT WAS UNDONE IS SHOWN NO MORE. What the look read by its list is held under
        // the id that came WITH the list (the folder's after the second storing), so the folder's id is
        // another now: it is listed, and the part is read. (Held under the id the question was answered
        // with, the one question would say that nothing changed.)
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/0", cast.bobby)
            ]
        );
        assert_eq!(said(&me, &team), ["One".to_string()].into());
    });
}

#[test]
fn what_a_teammate_stored_for_the_person_between_a_looks_question_and_its_list_and_the_network_undid_is_shown_no_more(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let under = format!("d/{team}/{}/", cast.me);
        let theirs = format!("{} d/T/{}", cast.bobby, cast.me);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello"]);
        me.refresh(&team);
        bobby.write(minute(2), &team, &alone(cast.me), says("One"));
        let one = stored_under(&world, cast.bobby, &under);

        // A LOOK ASKS FOR THE IDS OF THE CONVERSATIONS' FOLDERS (its second question: the first is for the
        // members' folders of the team), and that question is not answered yet. BOBBY WRITES TO THE PERSON
        // AGAIN MEANWHILE. Then it is answered, and the look lists his folder as it is AFTER that storing.
        me.clock(minute(3));
        let look = look_held_at(&me, &team, "app_ids_of", 1);
        bobby.write(minute(3), &team, &alone(cast.me), says("Two"));
        assert!(look_goes_on(&me, look));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "One", "Two"]);

        // THE NETWORK UNDID THAT STORING: the folder has the id again that the question was answered with.
        put_back(&world, cast.bobby, &under, &one);
        // Looked at again, what was undone is shown no more: the folder is held under the id that came
        // with its list, which is another than it has now, so it is listed and the part is read.
        let asked = world.asked();
        assert!(me.refresh(&team));
        let of_theirs: Vec<String> = asked_of(&world, asked, &team, "d/")
            .into_iter()
            .filter(|what| !what.starts_with("ids "))
            .collect();
        assert_eq!(
            of_theirs,
            [format!("list {theirs}"), format!("read {theirs}/0")]
        );
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "One"]);
    });
}

#[test]
fn a_members_part_that_is_not_the_one_the_list_named_leaves_the_folders_id_not_known() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        let under = format!("t/{team}/");
        me.refresh(&team);
        bobby.write(minute(1), &team, "general", says("One"));
        let one = stored_under(&world, cast.bobby, &under);

        // A LOOK LISTS BOBBY'S FOLDER, and the list is not answered yet: it says the folder as it is NOW,
        // with its id. BOBBY WRITES A SECOND LINE MEANWHILE (the part is stored again). Then the list is
        // answered, and the look reads the part: IT IS NOT THE ONE THE LIST NAMES.
        me.clock(minute(2));
        let look = look_held_at(&me, &team, "app_folder_of", 0);
        bobby.write(minute(2), &team, "general", says("Two"));
        assert!(look_goes_on(&me, look));
        // What was read is shown: it is bobby's word, whenever he stored it.
        assert_eq!(
            said(&me, &team),
            ["One".to_string(), "Two".to_string()].into()
        );

        // THE NETWORK UNDID THE SECOND STORING: the folder has the id again that came with the list.
        put_back(&world, cast.bobby, &under, &one);
        // LOOKED AT AGAIN, WHAT WAS UNDONE IS SHOWN NO MORE: the list's id names the folder as it was
        // BEFORE that storing, and what was read is not that, so no id of the folder is held with it. The
        // folder is listed, and the part, which is another than the one held, is read.
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/0", cast.bobby)
            ]
        );
        assert_eq!(said(&me, &team), ["One".to_string()].into());
    });
}

#[test]
fn a_members_part_that_was_listed_and_is_there_no_more_leaves_the_folders_id_not_known() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        let under = format!("t/{team}/");
        fill(&world, cast.bobby, &team, 0..1);
        me.refresh(&team);
        let short = stored_under(&world, cast.bobby, &under);
        fill(&world, cast.bobby, &team, 1..2);
        let long = stored_under(&world, cast.bobby, &under);
        assert_eq!((short.len(), long.len()), (1, 2));

        // A LOOK LISTS BOBBY'S FOLDER (two parts), and the list is not answered yet. THE NETWORK UNDOES
        // THE STORING OF THE SECOND PART MEANWHILE. Then the list is answered, and the look asks for the
        // part the list names: IT IS NOT THERE.
        me.clock(minute(3));
        let look = look_held_at(&me, &team, "app_folder_of", 0);
        put_back(&world, cast.bobby, &under, &short);
        look_goes_on(&me, look);
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..1));

        // THAT STORING ARRIVES AFTER ALL: the folder has the id again that came with the list.
        put_back(&world, cast.bobby, &under, &long);
        // LOOKED AT AGAIN, THE SECOND PART IS READ: what is held is not what the list's id names (a part
        // of it is not held), so no id of the folder is held with it, and the folder is listed. (Held
        // under the list's id, the one question would say that nothing changed, and the part would be
        // shown by no look.)
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/1", cast.bobby)
            ]
        );
        assert_eq!(said(&me, &team), filled(cast.bobby, 0..2));
    });
}

#[test]
fn a_teammates_part_that_is_not_the_one_the_list_named_leaves_the_folders_id_not_known() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let under = format!("d/{team}/{}/", cast.me);
        let theirs = format!("{} d/T/{}", cast.bobby, cast.me);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello"]);
        me.refresh(&team);
        bobby.write(minute(2), &team, &alone(cast.me), says("One"));
        let one = stored_under(&world, cast.bobby, &under);

        // A LOOK LISTS THE FOLDER BOBBY KEEPS FOR THE PERSON (the first folder it lists: nothing of the
        // team's changed), and the list is not answered yet. BOBBY WRITES AGAIN MEANWHILE. Then the list
        // is answered, and the look reads the part: it is not the one the list names.
        me.clock(minute(3));
        let look = look_held_at(&me, &team, "app_folder_of", 0);
        bobby.write(minute(3), &team, &alone(cast.me), says("Two"));
        assert!(look_goes_on(&me, look));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "One", "Two"]);

        // THE NETWORK UNDID THAT STORING: the folder has the id again that came with the list. Looked at
        // again, what was undone is shown no more: no id of the folder was held with what was read.
        put_back(&world, cast.bobby, &under, &one);
        let asked = world.asked();
        assert!(me.refresh(&team));
        let of_theirs: Vec<String> = asked_of(&world, asked, &team, "d/")
            .into_iter()
            .filter(|what| !what.starts_with("ids "))
            .collect();
        assert_eq!(
            of_theirs,
            [format!("list {theirs}"), format!("read {theirs}/0")]
        );
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "One"]);
    });
}

#[test]
fn a_teammates_part_that_was_listed_and_is_there_no_more_leaves_the_folders_id_not_known() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let under = format!("d/{team}/{}/", cast.me);
        let theirs = format!("{} d/T/{}", cast.bobby, cast.me);
        let written = two_parts_for(&world, &bobby, &team, cast.me);
        let long = stored_under(&world, cast.bobby, &under);
        let short: Vec<(String, Vec<u8>)> = long
            .iter()
            .filter(|(path, _)| !path.ends_with("/1"))
            .cloned()
            .collect();
        assert_eq!((short.len(), long.len()), (1, 2));
        // (The person read the conversation while its second part was not stored yet.)
        put_back(&world, cast.bobby, &under, &short);
        let first = &written[..written.len() - 1];
        assert_eq!(said_alone(&me, &team, cast.bobby), first);
        me.refresh(&team);
        put_back(&world, cast.bobby, &under, &long);

        // A LOOK LISTS BOBBY'S FOLDER FOR THE PERSON (two parts), and the list is not answered yet. THE
        // NETWORK UNDOES THE STORING OF THE SECOND PART MEANWHILE. Then the list is answered, and the
        // look asks for the part the list names: it is not there.
        me.clock(minute(20));
        let look = look_held_at(&me, &team, "app_folder_of", 0);
        put_back(&world, cast.bobby, &under, &short);
        look_goes_on(&me, look);
        assert_eq!(said_alone(&me, &team, cast.bobby), first);

        // THAT STORING ARRIVES AFTER ALL: the folder has the id again that came with the list. Looked at
        // again, the second part is read: no id of the folder was held with what the look read.
        put_back(&world, cast.bobby, &under, &long);
        let asked = world.asked();
        assert!(me.refresh(&team));
        let of_theirs: Vec<String> = asked_of(&world, asked, &team, "d/")
            .into_iter()
            .filter(|what| !what.starts_with("ids "))
            .collect();
        assert_eq!(
            of_theirs,
            [format!("list {theirs}"), format!("read {theirs}/1")]
        );
        assert_eq!(said_alone(&me, &team, cast.bobby), written);
    });
}

#[test]
fn a_folder_that_changed_while_files_read_it_is_a_member_who_could_not_be_read() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        bobby.write(minute(1), &team, "general", says("Morning"));
        me.refresh(&team);
        bobby.write(minute(2), &team, "general", says("Noon"));

        // FILES REFUSES TO ANSWER BOBBY'S FOLDER: it changed while Files read it (Files reads a folder of
        // more than 200 entries in pages, and answers nothing mixed: "ask again").
        me.on(|host| host.folder_changed = Some("t/"));
        let asked = world.asked();
        me.refresh(&team);
        // THE LOOK DOES NOT ASK AGAIN BY ITSELF: the folder was asked for once, and no part was read.
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [folders(&members), format!("list {} t/T", cast.bobby)]
        );
        // HE IS A MEMBER WHO COULD NOT BE READ: he is named, and what was read of him before is shown.
        assert_eq!(me.team(&team).unread_from, [cast.bobby]);
        assert_eq!(said(&me, &team), ["Morning".to_string()].into());

        // THE NEXT LOOK READS HIM: his folder is listed, and the part that is another is read.
        let asked = world.asked();
        assert!(me.refresh(&team));
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/0", cast.bobby)
            ]
        );
        assert_eq!(
            said(&me, &team),
            ["Morning".to_string(), "Noon".to_string()].into()
        );
        assert!(me.team(&team).unread_from.is_empty());
    });
}

#[test]
fn a_members_folder_that_is_there_no_more_when_it_is_listed_holds_nothing_and_is_no_failure() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        let under = format!("t/{team}/");
        bobby.write(minute(1), &team, "general", says("One"));
        me.refresh(&team);
        assert_eq!(said(&me, &team), ["One".to_string()].into());
        bobby.write(minute(2), &team, "general", says("Two"));

        // A LOOK ASKS FOR THE FOLDERS' IDS, and the question is not answered yet: its answer says that
        // bobby's folder is another. MEANWHILE THE NETWORK UNDOES ALL THAT BOBBY STORED FOR THE TEAM: he has
        // no such folder. Then the question is answered, and the look lists the folder: Files says none.
        me.clock(minute(3));
        let look = look_held_at(&me, &team, "app_ids_of", 0);
        put_back(&world, cast.bobby, &under, &[]);
        assert!(look_goes_on(&me, look));
        // NOTHING OF HIS IS HELD ANY LONGER, AND HE IS NOT NAMED: a folder that is not there is what Files
        // said, and no failure to read him.
        assert!(said(&me, &team).is_empty());
        assert!(me.team(&team).unread_from.is_empty());
        // (Nor is anything left for the next look: the one question says that he has no folder.)
        let asked = world.asked();
        assert!(!me.refresh(&team));
        assert_eq!(asked_of(&world, asked, &team, "t/"), [folders(&members)]);
    });
}

#[test]
fn a_teammates_folder_that_is_there_no_more_when_it_is_listed_holds_nothing_and_is_no_failure() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let under = format!("d/{team}/{}/", cast.me);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello"]);
        me.refresh(&team);
        bobby.write(minute(2), &team, &alone(cast.me), says("More"));

        // A LOOK ASKS FOR THE IDS OF THE CONVERSATIONS' FOLDERS (its second question), and that question
        // is not answered yet: its answer says that bobby's folder for the person is another. MEANWHILE
        // THE NETWORK UNDOES ALL THAT HE STORED FOR THE PERSON. Then the question is answered, and the look
        // lists the folder: Files says none.
        me.clock(minute(3));
        let look = look_held_at(&me, &team, "app_ids_of", 1);
        put_back(&world, cast.bobby, &under, &[]);
        assert!(look_goes_on(&me, look));
        // Nothing of what he wrote is held any longer, and the conversation is not one that failed.
        assert!(said_alone(&me, &team, cast.bobby).is_empty());
        assert!(me.team(&team).unread_from.is_empty());
        assert!(!me.refresh(&team));
    });
}

#[test]
fn what_a_member_stored_between_a_looks_question_and_its_list_and_the_network_undid_is_not_shown_from_the_device(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let under = format!("t/{team}/");
        me.refresh(&team);
        bobby.write(minute(1), &team, "general", says("One"));
        let one = stored_under(&world, cast.bobby, &under);
        // (As above: the look's question is answered with the id bobby's folder had BEFORE his second
        // storing, and its list says the folder AFTER it.)
        me.clock(minute(2));
        let look = look_held_at(&me, &team, "app_ids_of", 0);
        bobby.write(minute(2), &team, "general", says("Two"));
        assert!(look_goes_on(&me, look));
        // THE NETWORK UNDID THE SECOND STORING, and the plugin is started again. What was undone is not
        // shown from the device: the device too was told the id that came WITH the list, which is another
        // than the folder has now, so the folder is listed and the part is read.
        put_back(&world, cast.bobby, &under, &one);
        let me = again(&world, me);
        assert_eq!(said(&me, &team), ["One".to_string()].into());
    });
}

// ------- the person's own file of a team is stored while a look is under way

#[test]
fn a_look_that_was_under_way_when_the_person_wrote_in_a_channel_does_not_put_back_what_was_held_before(
) {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, "general", says("Hello"));
        me.refresh(&team);
        bobby.write(minute(2), &team, "general", says("More"));

        // A LOOK IS UNDER WAY: it asked for the folders' ids, and the question is not answered yet (its
        // answer says the id the person's own folder has NOW). THE PERSON WRITES IN THE CHANNEL MEANWHILE;
        // then the question is answered.
        me.clock(minute(3));
        let refresh = psio::to_pssz(&(team.clone(),));
        let send = psio::to_pssz(&(team.clone(), "general".to_string(), says("Mine")));
        let (look, sent) = me.on(move |host| {
            host.park = Some(("ipfs", "app_ids_of"));
            let look = host.begin("refresh", refresh);
            let sent = host.begin("send", send);
            let sent = host.answered(sent).is_some_and(|sent| sent.is_ok());
            host.release();
            (host.answered(look), sent)
        });
        assert!(sent);
        // WHAT THE LOOK WAS TOLD IS NOT APPLIED: the person's own file was stored while it read, and it
        // would put back what that file held before they wrote (its folder had the id still that the look
        // held: nothing of it was listed). THE LOOK READS THE TEAM AGAIN, from its question on: what the
        // person wrote is shown, and what bobby wrote.
        assert_eq!(look, Some(Ok(psio::to_pssz(&true))));
        assert_eq!(
            said(&me, &team),
            ["Hello".to_string(), "More".to_string(), "Mine".to_string()].into()
        );
        // (Nothing is left for the next look to find.)
        assert!(!me.refresh(&team));
    });
}

#[test]
fn a_look_that_was_under_way_when_the_persons_storing_in_a_channel_ended_does_not_put_back_what_was_held_before(
) {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, "general", says("Hello"));
        me.refresh(&team);
        bobby.write(minute(2), &team, "general", says("More"));

        // THE PERSON WRITES IN THE CHANNEL, and the storing is under way: Files does not have it yet. A LOOK
        // BEGINS MEANWHILE. It is told the id the person's own folder has BEFORE the storing, and is held
        // back at the list of bobby's folder. THE STORING ENDS; then the look goes on.
        me.clock(minute(3));
        let refresh = psio::to_pssz(&(team.clone(),));
        let send = psio::to_pssz(&(team.clone(), "general".to_string(), says("Mine")));
        let (look, sent) = me.on(move |host| {
            host.hold_store = true;
            let sent = host.begin("send", send);
            host.park = Some(("ipfs", "app_folder_of"));
            let look = host.begin("refresh", refresh);
            host.store_held();
            let sent = host.answered(sent).is_some_and(|sent| sent.is_ok());
            host.release();
            (host.answered(look), sent)
        });
        assert!(sent);
        // WHAT THE LOOK WAS TOLD IS NOT APPLIED: the person's file was stored while it read (a storing
        // counts where it ENDS), and what the look holds of that file is what it held before. It reads the
        // team again: the person's line is shown, and what bobby wrote.
        assert_eq!(look, Some(Ok(psio::to_pssz(&true))));
        assert_eq!(
            said(&me, &team),
            ["Hello".to_string(), "More".to_string(), "Mine".to_string()].into()
        );
        assert!(!me.refresh(&team));
    });
}

#[test]
fn a_look_that_ended_while_the_person_was_storing_leaves_no_id_of_their_folder_that_is_older_than_the_storing(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let under = format!("t/{team}/");
        bobby.write(minute(1), &team, "general", says("Hello"));
        me.refresh(&team);
        let before = stored_under(&world, cast.me, &under);

        // THE PERSON WRITES IN THE CHANNEL, and the storing is under way. A LOOK BEGINS AND ENDS MEANWHILE:
        // the person's folder has the id still that it had BEFORE the storing, and is held under it. Then
        // the storing ends.
        me.clock(minute(2));
        let refresh = psio::to_pssz(&(team.clone(),));
        let send = psio::to_pssz(&(team.clone(), "general".to_string(), says("Mine")));
        let sent = me.on(move |host| {
            host.hold_store = true;
            let sent = host.begin("send", send);
            let look = host.begin("refresh", refresh);
            assert!(host.answered(look).is_some_and(|look| look.is_ok()));
            host.store_held();
            host.answered(sent).is_some_and(|sent| sent.is_ok())
        });
        assert!(sent);
        assert_eq!(
            said(&me, &team),
            ["Hello".to_string(), "Mine".to_string()].into()
        );

        // THE NETWORK UNDID THE STORING: the person's folder has the id again that the look held it under.
        put_back(&world, cast.me, &under, &before);
        // Looked at again, what was undone is shown no more: the id of the folder is NOT KNOWN from the end
        // of a storing on, whatever a look held of it meanwhile, so the folder is listed.
        assert!(me.refresh(&team));
        assert_eq!(said(&me, &team), ["Hello".to_string()].into());
    });
}

// --- what the person wrote to one teammate is stored while a look is under way

#[test]
fn a_look_that_was_under_way_when_the_persons_storing_for_a_teammate_ended_does_not_put_back_what_was_held_before(
) {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        me.write(minute(2), &team, &alone(cast.bobby), says("First"));
        me.refresh(&team);
        assert_eq!(said_alone(&me, &team, cast.bobby), ["Hello", "First"]);
        bobby.write(minute(3), &team, &alone(cast.me), says("More"));

        // THE PERSON WRITES TO BOBBY, and the storing is under way: Files does not have it yet. A LOOK
        // BEGINS MEANWHILE. It is told the id the person's folder for bobby has BEFORE the storing, and is
        // held back at the list of bobby's folder for the person. THE STORING ENDS; then the look goes on.
        me.clock(minute(4));
        let refresh = psio::to_pssz(&(team.clone(),));
        let send = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("Second")));
        let (look, sent) = me.on(move |host| {
            host.hold_store = true;
            let sent = host.begin("send", send);
            host.park = Some(("ipfs", "app_folder_of"));
            let look = host.begin("refresh", refresh);
            host.store_held();
            let sent = host.answered(sent).is_some_and(|sent| sent.is_ok());
            host.release();
            (host.answered(look), sent)
        });
        assert!(sent);
        // WHAT THE LOOK WAS TOLD IS NOT APPLIED: the person's file was stored while it read (a storing
        // counts where it ENDS), and what the look holds of that file is what it held before. It reads the
        // conversation again: the person's line is shown, and what bobby wrote.
        assert_eq!(look, Some(Ok(psio::to_pssz(&true))));
        assert_eq!(
            said_alone(&me, &team, cast.bobby),
            ["Hello", "First", "More", "Second"]
        );
        assert!(!me.refresh(&team));
    });
}

#[test]
fn a_look_that_ended_while_the_person_was_storing_for_a_teammate_leaves_no_id_of_that_folder_that_is_older_than_the_storing(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let under = format!("d/{team}/{}/", cast.bobby);
        me.write(minute(1), &team, &alone(cast.bobby), says("First"));
        me.refresh(&team);
        let before = stored_under(&world, cast.me, &under);

        // THE PERSON WRITES TO BOBBY AGAIN, and the storing is under way. A LOOK BEGINS AND ENDS MEANWHILE:
        // the person's folder for bobby has the id still that it had BEFORE the storing, and is held under
        // it. Then the storing ends.
        me.clock(minute(2));
        let refresh = psio::to_pssz(&(team.clone(),));
        let send = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("Second")));
        let sent = me.on(move |host| {
            host.hold_store = true;
            let sent = host.begin("send", send);
            let look = host.begin("refresh", refresh);
            assert!(host.answered(look).is_some_and(|look| look.is_ok()));
            host.store_held();
            host.answered(sent).is_some_and(|sent| sent.is_ok())
        });
        assert!(sent);
        assert_eq!(said_alone(&me, &team, cast.bobby), ["First", "Second"]);

        // THE NETWORK UNDID THE STORING: the folder has the id again that the look held it under.
        put_back(&world, cast.me, &under, &before);
        // Looked at again, what was undone is shown no more: the id of the folder is NOT KNOWN from the end
        // of a storing on, whatever a look held of it meanwhile, so the folder is listed.
        assert!(me.refresh(&team));
        assert_eq!(said_alone(&me, &team, cast.bobby), ["First"]);
    });
}

// --- the storings of one file run one after another

/// Whether a call that was begun has been answered, and with no failure.
fn went_well(host: &mut Host, request: u64) -> bool {
    host.answered(request).is_some_and(|answer| answer.is_ok())
}

/// WHAT IS STORED of the person's own file of the team, read by the test's pen (which stores the part
/// again as it is: nothing is asked of a plugin after it): the first word of each message in its first part.
fn stored_words(world: &World, member: &str, team: &str) -> BTreeSet<String> {
    let mut words = BTreeSet::new();
    world.rewrite(member, team, |stored| {
        words = first_words(&stored.entries);
    });
    words
}

/// The same of what `from` wrote to `to` alone.
fn stored_words_alone(world: &World, from: &str, to: &str, team: &str) -> BTreeSet<String> {
    let mut words = BTreeSet::new();
    world.rewrite_direct(from, to, team, |entries| {
        words = first_words(entries);
    });
    words
}

fn first_words(entries: &[Entry]) -> BTreeSet<String> {
    entries
        .iter()
        .filter(|entry| entry.kind == TEXT)
        .filter_map(|entry| entry.text.split(' ').next().map(str::to_string))
        .collect()
}

fn all(words: &[&str]) -> BTreeSet<String> {
    words.iter().map(|word| word.to_string()).collect()
}

/// The word "Old" with a picture.
fn old_picture() -> NewMessage {
    NewMessage {
        text: "Old".to_string(),
        ..a_picture()
    }
}

#[test]
fn messages_sent_in_a_channel_while_one_of_the_persons_is_being_stored_are_all_stored() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, "general", says("First"));

        // THE PERSON WRITES IN THE CHANNEL, and the storing is under way: Files does not have it yet. THEY
        // WRITE TWICE MORE before that write is answered. Then it is answered.
        me.clock(minute(2));
        let send = |words: &str| psio::to_pssz(&(team.clone(), "general".to_string(), says(words)));
        let sends = [send("Second"), send("Third"), send("Fourth")];
        let sent = me.on(move |host| {
            host.hold_store = true;
            let sent = sends.map(|send| host.begin("send", send));
            host.store_held();
            sent.map(|sent| went_well(host, sent))
        });
        // EACH WAS SENT: none of them waits for anything still.
        assert_eq!(sent, [true; 3]);
        // AND EACH IS STORED. Every storing after the first waited for the one before it and added to the
        // part as that one left it. (Begun at once, each would have added to the part as it was before the
        // first, and the write that came last would have left only its own line beside the old one.)
        assert_eq!(
            stored_words(&world, cast.me, &team),
            all(&["First", "Second", "Third", "Fourth"])
        );
    });
}

#[test]
fn a_message_sent_while_the_person_frees_space_in_the_same_file_is_stored() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, "plans", says("Old"));
        me.set_history(minute(2), &team, "plans", 1);

        // Two days on the line is past the limit. THE PERSON FREES THE SPACE, and the storing is under way:
        // Files still has the part with the line in it. THEY WRITE IN THE TEAM'S FIRST CHANNEL, which is
        // kept in the same file, before that write is answered. Then it is answered.
        me.clock(minute(2) + 2 * DAY_MS);
        let free = psio::to_pssz(&(team.clone(), "plans".to_string()));
        let send = psio::to_pssz(&(team.clone(), "general".to_string(), says("New")));
        let (freed, sent) = me.on(move |host| {
            host.hold_store = true;
            let freed = host.begin("free_space", free);
            let sent = host.begin("send", send);
            host.store_held();
            (went_well(host, freed), went_well(host, sent))
        });
        assert!(freed && sent);
        // THE FILE HOLDS THE NEW LINE, and the old one no more. (Stored at once, the message would have been
        // written over by the part the freeing had read before it.)
        assert_eq!(stored_words(&world, cast.me, &team), all(&["New"]));
    });
}

#[test]
fn messages_sent_to_a_teammate_while_one_of_the_persons_is_being_stored_are_all_stored() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), says("First"));

        // THE PERSON WRITES TO BOBBY, and the storing is under way. THEY WRITE TWICE MORE before that write
        // is answered. Then it is answered.
        me.clock(minute(2));
        let send = |words: &str| psio::to_pssz(&(team.clone(), alone(cast.bobby), says(words)));
        let sends = [send("Second"), send("Third"), send("Fourth")];
        let sent = me.on(move |host| {
            host.hold_store = true;
            let sent = sends.map(|send| host.begin("send", send));
            host.store_held();
            sent.map(|sent| went_well(host, sent))
        });
        assert_eq!(sent, [true; 3]);
        // EACH IS STORED in the file the person keeps for bobby: as in a channel.
        assert_eq!(
            stored_words_alone(&world, cast.me, cast.bobby, &team),
            all(&["First", "Second", "Third", "Fourth"])
        );
    });
}

#[test]
fn a_message_sent_to_a_teammate_while_the_person_frees_space_in_that_file_is_stored() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), says("Old"));
        me.set_history(minute(2), &team, &alone(cast.bobby), 1);

        // Two days on the line is past the limit. THE PERSON FREES THE SPACE, and the storing is under way.
        // THEY WRITE TO BOBBY before that write is answered. Then it is answered.
        me.clock(minute(2) + 2 * DAY_MS);
        let free = psio::to_pssz(&(team.clone(), alone(cast.bobby)));
        let send = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("New")));
        let (freed, sent) = me.on(move |host| {
            host.hold_store = true;
            let freed = host.begin("free_space", free);
            let sent = host.begin("send", send);
            host.store_held();
            (went_well(host, freed), went_well(host, sent))
        });
        assert!(freed && sent);
        // THE FILE HOLDS THE NEW LINE, and the old one no more.
        assert_eq!(
            stored_words_alone(&world, cast.me, cast.bobby, &team),
            all(&["New"])
        );
    });
}

#[test]
fn a_storing_waits_for_no_storing_of_another_file() {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            team,
            ..
        } = garden(cast);
        let orchard = me.create_team("Orchard");

        // THE PERSON WRITES IN A CHANNEL, and the storing is under way. What they write meanwhile to one
        // teammate, and in another team of theirs, is kept in other files: each is stored and answered
        // while the first storing is under way still.
        me.clock(minute(1));
        let held = psio::to_pssz(&(team.clone(), "general".to_string(), says("Held")));
        let to_bobby = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("Alone")));
        let elsewhere = psio::to_pssz(&(orchard, "general".to_string(), says("Elsewhere")));
        let (to_bobby, elsewhere) = me.on(move |host| {
            host.hold_store = true;
            host.begin("send", held);
            let to_bobby = host.begin("send", to_bobby);
            let elsewhere = host.begin("send", elsewhere);
            (went_well(host, to_bobby), went_well(host, elsewhere))
        });
        // The file for one teammate is not the person's own file of the team ...
        assert!(to_bobby);
        // ... and a file of one team is not a file of another.
        assert!(elsewhere);
    });
}

#[test]
fn space_freed_while_a_message_of_the_persons_is_being_stored_in_the_same_file_leaves_the_message()
{
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // (A line with a picture: a storing does not leave it out by itself, only the freeing takes it.)
        me.write(minute(1), &team, "plans", old_picture());
        me.set_history(minute(2), &team, "plans", 1);

        // THE OTHER WAY ROUND: the person writes in the team's first channel, and the storing is under way.
        // THEY FREE THE SPACE before that write is answered. Then it is answered.
        me.clock(minute(2) + 2 * DAY_MS);
        let send = psio::to_pssz(&(team.clone(), "general".to_string(), says("New")));
        let free = psio::to_pssz(&(team.clone(), "plans".to_string()));
        let (sent, freed) = me.on(move |host| {
            host.hold_store = true;
            let sent = host.begin("send", send);
            let freed = host.begin("free_space", free);
            host.store_held();
            (went_well(host, sent), went_well(host, freed))
        });
        assert!(sent && freed);
        // THE FILE HOLDS THE NEW LINE, and the old one no more: the freeing looked at the file only when its
        // turn came, and found the part as the message's storing left it. (Begun at once, it would have
        // been written over by the part the message's storing had read before it: the old line back, and
        // its picture gone. What a freeing loses that reads the part before its turn is not a line, which
        // it would put back: `space_freed_while_a_change_of_the_limit_is_being_stored_leaves_the_change`.)
        assert_eq!(stored_words(&world, cast.me, &team), all(&["New"]));
    });
}

#[test]
fn space_freed_while_a_message_to_a_teammate_is_being_stored_leaves_the_message() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, &alone(cast.bobby), old_picture());
        me.set_history(minute(2), &team, &alone(cast.bobby), 1);

        // The person writes to bobby, and the storing is under way. THEY FREE THE SPACE before that write
        // is answered. Then it is answered.
        me.clock(minute(2) + 2 * DAY_MS);
        let send = psio::to_pssz(&(team.clone(), alone(cast.bobby), says("New")));
        let free = psio::to_pssz(&(team.clone(), alone(cast.bobby)));
        let (sent, freed) = me.on(move |host| {
            host.hold_store = true;
            let sent = host.begin("send", send);
            let freed = host.begin("free_space", free);
            host.store_held();
            (went_well(host, sent), went_well(host, freed))
        });
        assert!(sent && freed);
        // THE FILE HOLDS THE NEW LINE, and the old one no more: as the person's own file of the team.
        assert_eq!(
            stored_words_alone(&world, cast.me, cast.bobby, &team),
            all(&["New"])
        );
    });
}

#[test]
fn a_storing_that_failed_leaves_the_file_to_the_next() {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            team,
            ..
        } = garden(cast);
        me.clock(minute(1));
        let send = |words: &str| psio::to_pssz(&(team.clone(), "general".to_string(), says(words)));

        // FILES TAKES NO WRITE, and what the person sends fails. Then it takes them again: the next message
        // is stored, and waits for nothing.
        let (failed, next) = (send("Failed"), send("Next"));
        let sent = me.on(move |host| {
            host.failing = Some(("ipfs", "app_write"));
            host.raw("send", failed).expect_err("Files takes no write");
            host.failing = None;
            let sent = host.begin("send", next);
            went_well(host, sent)
        });
        assert!(sent);
    });
}

#[test]
fn a_storing_whose_call_was_let_go_of_leaves_the_file_to_the_next() {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            team,
            ..
        } = garden(cast);
        me.clock(minute(1));
        let send = |words: &str| psio::to_pssz(&(team.clone(), "general".to_string(), says(words)));

        // THE PERSON WRITES, the storing is under way, and whoever asked for it lets go of the call (the
        // page went away): its write is never answered here. The next message is stored, and waits for
        // nothing.
        let (gone, next) = (send("Gone"), send("Next"));
        let sent = me.on(move |host| {
            host.hold_store = true;
            let gone = host.begin("send", gone);
            host.withdraw(gone);
            let sent = host.begin("send", next);
            went_well(host, sent)
        });
        assert!(sent);
    });
}

// --- every file that is read, changed and written has its turn: the person's own record, and the
// --- invitations to one account

/// The ids of the messages the person saved in the team.
fn saved_ids(me: &Peer, team: &str) -> BTreeSet<String> {
    me.call::<_, Vec<Found>>("saved", (team.to_string(),))
        .into_iter()
        .map(|found| found.line.id)
        .collect()
}

/// The names of the teams the person is on.
fn team_names(peer: &Peer) -> BTreeSet<String> {
    peer.teams().into_iter().map(|team| team.name).collect()
}

#[test]
fn two_messages_saved_while_the_first_is_being_stored_are_both_saved() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let first = bobby.write(minute(1), &team, "general", says("First"));
        let second = bobby.write(minute(2), &team, "general", says("Second"));
        me.refresh(&team);

        // THE PERSON SAVES A MESSAGE, and the storing of their record is under way: Files does not have it
        // yet. THEY SAVE ANOTHER before that write is answered. Then it is answered.
        let save = |line: &str| psio::to_pssz(&(team.clone(), line.to_string(), true));
        let saves = [save(&first.id), save(&second.id)];
        let saved = me.on(move |host| {
            host.hold_store = true;
            let saved = saves.map(|save| host.begin("save", save));
            host.store_held();
            saved.map(|saved| went_well(host, saved))
        });
        assert_eq!(saved, [true; 2]);
        // BOTH ARE IN THE RECORD THAT IS STORED: the plugin started again reads both. (Begun at once, each
        // would have changed the record as it was before the first, and the write that came last would
        // have left only its own.)
        let me = again(&world, me);
        assert_eq!(saved_ids(&me, &team), [first.id, second.id].into());
    });
}

#[test]
fn a_team_made_while_the_persons_record_is_being_stored_is_theirs_and_what_was_stored_is_too() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let first = bobby.write(minute(1), &team, "general", says("First"));
        me.refresh(&team);

        // THE PERSON SAVES A MESSAGE, and the storing of their record is under way. THEY MAKE A TEAM before
        // that write is answered. Then it is answered.
        let save = psio::to_pssz(&(team.clone(), first.id.clone(), true));
        let make = psio::to_pssz(&("Orchard".to_string(),));
        let (saved, made) = me.on(move |host| {
            host.hold_store = true;
            let saved = host.begin("save", save);
            let made = host.begin("create_team", make);
            host.store_held();
            (went_well(host, saved), went_well(host, made))
        });
        assert_eq!((saved, made), (true, true));
        // THE RECORD THAT IS STORED HAS BOTH: the team is the person's, and the message is saved.
        let me = again(&world, me);
        assert_eq!(
            (team_names(&me), saved_ids(&me, &team)),
            (all(&["Garden", "Orchard"]), [first.id].into())
        );
    });
}

#[test]
fn a_team_joined_while_the_persons_record_is_being_stored_is_theirs_and_what_was_stored_is_too() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let first = bobby.write(minute(1), &team, "general", says("First"));
        me.refresh(&team);
        let orchard = bobby.create_team("Orchard");
        bobby.invite(&orchard, cast.me);

        // THE PERSON SAVES A MESSAGE, and the storing of their record is under way. THEY JOIN THE TEAM
        // bobby invited them to before that write is answered. Then it is answered.
        let save = psio::to_pssz(&(team.clone(), first.id.clone(), true));
        let join = psio::to_pssz(&(cast.bobby.to_string(),));
        let (saved, joined) = me.on(move |host| {
            host.hold_store = true;
            let saved = host.begin("save", save);
            let joined = host.begin("join", join);
            host.store_held();
            (went_well(host, saved), went_well(host, joined))
        });
        assert_eq!((saved, joined), (true, true));
        // THE RECORD THAT IS STORED HAS BOTH.
        let me = again(&world, me);
        assert_eq!(
            (team_names(&me), saved_ids(&me, &team)),
            (all(&["Garden", "Orchard"]), [first.id].into())
        );
    });
}

#[test]
fn two_invitations_to_one_account_while_the_first_is_being_stored_are_both_found() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let orchard = me.create_team("Orchard");

        // THE PERSON INVITES DANA TO ONE TEAM, and the storing of the invitations to her is under way: Files
        // does not have it yet. THEY INVITE HER TO THEIR OTHER TEAM before that write is answered. Then it
        // is answered.
        let invite = |team: &str| psio::to_pssz(&(team.to_string(), cast.dana.to_string()));
        let invites = [invite(&team), invite(&orchard)];
        let invited = me.on(move |host| {
            host.hold_store = true;
            let invited = invites.map(|invite| host.begin("invite", invite));
            host.store_held();
            invited.map(|invited| went_well(host, invited))
        });
        assert_eq!(invited, [true; 2]);
        // BOTH INVITATIONS ARE IN THE ONE FILE: she joins, and is on both teams. (Begun at once, each would
        // have added to the file as it was before the first, and the write that came last would have left
        // only its own invitation.)
        let dana = world.device(cast.dana);
        dana.join(cast.me);
        assert_eq!(team_names(&dana), all(&["Garden", "Orchard"]));
    });
}

#[test]
fn a_storing_of_the_persons_record_or_of_an_invitation_waits_for_no_storing_of_another_file() {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        let first = bobby.write(minute(1), &team, "general", says("First"));
        me.refresh(&team);

        // THE PERSON WRITES IN A CHANNEL, and the storing is under way. A message they save meanwhile is
        // kept in their record, another file: it is stored and answered while that storing is under way
        // still.
        me.clock(minute(2));
        let held = psio::to_pssz(&(team.clone(), "general".to_string(), says("Held")));
        let save = psio::to_pssz(&(team.clone(), first.id.clone(), true));
        let saved = me.on(move |host| {
            host.hold_store = true;
            host.begin("send", held);
            let saved = host.begin("save", save);
            let saved = went_well(host, saved);
            host.store_held();
            saved
        });
        assert!(saved);
        // THE PERSON SAVES IT NO LONGER, and the storing of their record is under way. An invitation they
        // send meanwhile is kept in the invitations to that account, another file again.
        let save = psio::to_pssz(&(team.clone(), first.id.clone(), false));
        let invite = psio::to_pssz(&(team.clone(), cast.dana.to_string()));
        let invited = me.on(move |host| {
            host.hold_store = true;
            host.begin("save", save);
            let invited = host.begin("invite", invite);
            let invited = went_well(host, invited);
            host.store_held();
            invited
        });
        assert!(invited);
    });
}

// ---- one teammate under either text of their account, in the calls ----

fn texts(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

/// The texts of a conversation's lines, as a call answers them.
fn shown(peer: &Peer, team: &str, conversation: &str) -> Result<Vec<String>, String> {
    peer.try_call::<_, Vec<Line>>("lines", (team.to_string(), conversation.to_string()))
        .map(|lines| lines.into_iter().map(|line| line.text).collect())
}

#[test]
fn a_call_reads_a_conversation_under_the_text_of_the_teammates_number_as_under_their_name() {
    each(|cast| {
        let Scene {
            world: _world,
            me,
            bobby,
            team,
        } = garden(cast);
        let hello = bobby.write(minute(1), &team, &alone(cast.me), says("Hello"));
        me.refresh(&team);
        let number = alone(&numbered(cast.bobby));

        // THE LINES, THE THREAD AND THE LIMIT of the conversation with bobby, asked for under the text of
        // his number.
        assert_eq!(shown(&me, &team, &number), Ok(texts(&["Hello"])));
        let thread = me.try_call::<_, Option<Thread>>(
            "thread",
            (team.clone(), number.clone(), hello.id.clone()),
        );
        assert_eq!(
            thread.map(|thread| thread.map(|thread| thread.root.id)),
            Ok(Some(hello.id.clone()))
        );
        let history = me.try_call::<_, History>("history", (team.clone(), number.clone()));
        assert_eq!(
            history.map(|history| history.managers),
            Ok(texts(&[cast.me, cast.bobby]))
        );
        // MARKED READ UNDER IT: the message waits no more.
        let marked = me.try_call::<_, bool>("mark_read", (team.clone(), number, hello.id));
        assert_eq!((marked, waits(&me, &team)), (Ok(true), vec![]));
    });
}

#[test]
fn a_call_writes_in_a_conversation_under_the_text_of_the_teammates_number_as_under_their_name() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let (name, number) = (alone(cast.bobby), alone(&numbered(cast.bobby)));

        // SENT UNDER THE TEXT OF BOBBY'S NUMBER: it is in the one conversation with him, and he reads it.
        me.clock(minute(1));
        let sent = me.try_call::<_, String>("send", (team.clone(), number.clone(), says("Hi")));
        assert_eq!(
            (sent.is_ok(), shown(&bobby, &team, &alone(cast.me))),
            (true, Ok(texts(&["Hi"])))
        );
        let hi = sent.unwrap();
        // CHANGED AND ANSWERED WITH A REACTION UNDER IT.
        let edit = (
            team.clone(),
            number.clone(),
            hi.clone(),
            "Hi there".to_string(),
        );
        let edited = me.try_call::<_, String>("edit", edit);
        assert_eq!(
            (edited.is_ok(), shown(&me, &team, &name)),
            (true, Ok(texts(&["Hi there"])))
        );
        let react = (team.clone(), number.clone(), hi, "+".to_string());
        let reacted = me.try_call::<_, String>("react", react);
        let reactions: Vec<String> = me
            .lines(&team, &name)
            .into_iter()
            .flat_map(|line| line.reactions)
            .map(|reaction| reaction.emoji)
            .collect();
        assert_eq!((reacted.is_ok(), reactions), (true, texts(&["+"])));
        // THE LIMIT CHANGED UNDER IT is the conversation's.
        me.clock(minute(2));
        let limited = me.try_call::<_, String>("set_history", (team.clone(), number.clone(), 1u32));
        let days = me.call::<_, History>("history", (team.clone(), name)).days;
        assert_eq!((limited.is_ok(), days), (true, 1));
        // SPACE FREED UNDER IT: what is past the limit is in the person's file for him no more.
        me.clock(minute(2) + 2 * DAY_MS);
        let freed = me.try_call::<_, String>("free_space", (team.clone(), number));
        assert_eq!(
            (
                freed.is_ok(),
                stored_words_alone(&world, cast.me, cast.bobby, &team)
            ),
            (true, all(&[]))
        );
    });
}

#[test]
fn a_call_under_a_text_that_is_no_teammates_fails_and_nothing_is_read_or_stored_under_it() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let stranger = alone(cast.dana);
        let of_her = |since: usize| {
            world
                .asked_since(since)
                .iter()
                .filter(|asked| asked.contains(cast.dana))
                .count()
        };

        // READ: the call fails in the query's words, and nothing was asked for under her account.
        let before = world.asked();
        let read = shown(&me, &team, &stranger);
        assert_eq!(
            (read, of_her(before)),
            (Err("that is not a teammate".to_string()), 0)
        );
        // WRITTEN: the same.
        let before = world.asked();
        let sent = me.try_call::<_, String>("send", (team.clone(), stranger, says("Psst")));
        assert_eq!(
            (sent, of_her(before)),
            (Err("that is not a teammate".to_string()), 0)
        );
    });
}

#[test]
fn a_call_that_names_a_teammate_while_the_team_is_read_for_the_first_time_waits_for_that_read() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // DANA JOINS AFTER CAROL DID, and writes to her. (Carol's own record does not name dana: who is on
        // the team she knows from its files.)
        me.invite(&team, cast.dana);
        let dana = world.device(cast.dana);
        assert_eq!(dana.join(cast.me), team);
        dana.write(minute(1), &team, &alone(cast.carol), says("Hello"));

        // CAROL'S PLUGIN STARTS, and its first read of the team is not answered yet WHEN A CALL NAMES DANA.
        let carol = world.device_with(cast.carol, |host| host.park = Some(("ipfs", "app_ids_of")));
        let lines = psio::to_pssz(&(team.clone(), alone(cast.dana)));
        let call = carol.on(move |host| host.begin("lines", lines));
        // THE CALL WAITS FOR THAT READ: dana is not refused because the team's files are not held yet.
        // Once they are, it is answered.
        let (waited, answer) = carol.on(move |host| {
            let waited = host.answered(call).is_none();
            host.release();
            (waited, host.answered(call))
        });
        let shown = answer.map(|answer| {
            answer.map(|body| {
                let lines: Vec<Line> = psio::from_pssz(&body).unwrap();
                lines.into_iter().map(|line| line.text).collect::<Vec<_>>()
            })
        });
        assert_eq!((waited, shown), (true, Some(Ok(texts(&["Hello"])))));
    });
}

// ---- a part that is not full does not end a file (the folder's list says which parts there are) ----

/// A short line of `member`'s in the team's first channel, for the test's pen.
fn short(member: &str, n: u64, word: &str) -> Entry {
    entry(
        &format!("{member}-{word}"),
        "general",
        minute(10 + n),
        word,
        &[],
    )
}

/// The first word of each line that part `n` of `member`'s file of the team holds, as it is stored.
/// (Read by the test's pen, which stores the part again as it is: asked for last in a scene.)
fn stored_in_part(world: &World, member: &str, team: &str, n: usize) -> BTreeSet<String> {
    let mut words = BTreeSet::new();
    world.rewrite_part(member, team, n, |stored| {
        words = first_words(&stored.entries);
    });
    words
}

#[test]
fn a_members_file_with_a_part_that_is_not_full_before_its_last_is_shown_whole() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let members = [cast.me, cast.bobby, cast.carol];
        // BOBBY'S FILE: a full part, and a second with one line.
        fill(&world, cast.bobby, &team, 0..1);
        world.rewrite_part(cast.bobby, &team, 1, |stored| {
            stored.entries.push(short(cast.bobby, 1, "One"))
        });
        me.refresh(&team);
        let first = format!("{}/0", cast.bobby);
        assert_eq!(said(&me, &team), all(&[&first, "One"]));

        // TWO DEVICES OF BOBBY'S STORED THE SECOND PART AT THE SAME MOMENT. One filled it and began a third;
        // the other's storing, which had not filled it, came second and lies over it. The second part is
        // not full, and the third is after it.
        world.rewrite_part(cast.bobby, &team, 1, |stored| {
            stored.entries.push(short(cast.bobby, 2, "Two"))
        });
        world.rewrite_part(cast.bobby, &team, 2, |stored| {
            stored.entries.push(short(cast.bobby, 3, "Three"))
        });
        let asked = world.asked();
        me.refresh(&team);
        // HIS FILE IS EVERY PART HIS FOLDER HAS: the part that is not full does not end it.
        let whole = all(&[&first, "One", "Two", "Three"]);
        assert_eq!(said(&me, &team), whole);
        // (His folder's list says which parts are others than those held: the two are read, and no other.)
        assert_eq!(
            asked_of(&world, asked, &team, "t/"),
            [
                folders(&members),
                format!("list {} t/T", cast.bobby),
                format!("read {} t/T/1", cast.bobby),
                format!("read {} t/T/2", cast.bobby)
            ]
        );
        // THE DEVICE KEEPS IT SO: started again, nothing is read and all of it is shown.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (said(&me, &team), asked_of(&world, asked, &team, "t/")),
            (whole.clone(), vec![folders(&members)])
        );
        // ON A DEVICE THAT KEPT NOTHING every part is read, and all of it is shown.
        let other = world.device_named(cast.me, "another");
        assert_eq!(said(&other, &team), whole);
    });
}

#[test]
fn the_persons_own_file_with_a_part_that_is_not_full_before_its_last_is_whole_and_grows_at_its_end()
{
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // THE PERSON'S FILE AS TWO DEVICES OF THEIRS LEFT IT: a full part, a second that is not full, and
        // a third after it.
        fill(&world, cast.me, &team, 0..1);
        world.rewrite_part(cast.me, &team, 1, |stored| {
            stored.entries.push(short(cast.me, 1, "One"))
        });
        world.rewrite_part(cast.me, &team, 2, |stored| {
            stored.entries.push(short(cast.me, 3, "Three"))
        });
        // THIS DEVICE LOOKS: every part its folder has is the person's file.
        me.refresh(&team);
        let first = format!("{}/0", cast.me);
        assert_eq!(said(&me, &team), all(&[&first, "One", "Three"]));

        // WHAT THEY WRITE NEXT GOES TO THE LAST PART, and not back to the one that is not full.
        me.write(minute(20), &team, "general", says("Four"));
        assert_eq!(
            (
                stored_in_part(&world, cast.me, &team, 1),
                stored_in_part(&world, cast.me, &team, 2)
            ),
            (all(&["One"]), all(&["Three", "Four"]))
        );
    });
}

#[test]
fn a_file_for_one_teammate_whose_first_part_the_network_undid_is_shown_again_once_it_has_a_first_part(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        // THE PERSON WROTE TO BOBBY until their file for him had a second part, and one line more.
        let mut written = two_parts_for(&world, &me, &team, cast.bobby);
        let later = written.split_off(written.len() - 1);
        assert_eq!(
            said_alone(&bobby, &team, cast.me),
            [&written[..], &later[..]].concat()
        );
        // THE NETWORK UNDID THE STORINGS OF THE FIRST PART: it is in Files no more. The second is.
        let place = (cast.me.to_string(), format!("d/{team}/{}/0", cast.bobby));
        assert!(world.shared(|world| world.files.remove(&place)).is_some());

        // A FILE IS ITS PARTS 0, 1, 2... WITHOUT A GAP: a folder with a part 1 and no part 0 is a file of no
        // parts. For bobby, and for the person too once this device has looked: what is held is what the
        // folder has, and what was written is shown no more.
        bobby.refresh(&team);
        me.refresh(&team);
        assert_eq!(
            (
                said_alone(&bobby, &team, cast.me),
                said_alone(&me, &team, cast.bobby)
            ),
            (vec![], vec![])
        );
        // THE PERSON WRITES TO BOBBY AGAIN: the line begins a first part, and what the folder has after it
        // is the file's again, for both. (What the undone part held is gone.)
        me.write(minute(30), &team, &alone(cast.bobby), says("Again"));
        bobby.refresh(&team);
        me.refresh(&team);
        let now = [&later[..], &["Again".to_string()][..]].concat();
        assert_eq!(
            (
                said_alone(&bobby, &team, cast.me),
                said_alone(&me, &team, cast.bobby)
            ),
            (now.clone(), now)
        );
    });
}

/// THE PERSON'S FILE AS TWO DEVICES OF THEIRS LEFT IT, and as this device holds it after a look: a
/// full part, a second that is not full ("One"), and a third after it ("Three").
fn with_a_part_that_is_not_full_before_the_last(cast: &Cast) -> Scene {
    let scene = garden(cast);
    fill(&scene.world, cast.me, &scene.team, 0..1);
    for (n, word) in [(1, "One"), (2, "Three")] {
        scene.world.rewrite_part(cast.me, &scene.team, n, |stored| {
            stored.entries.push(short(cast.me, n as u64, word))
        });
    }
    scene.me.refresh(&scene.team);
    scene
}

#[test]
fn space_freed_in_a_part_that_is_not_full_before_the_last_leaves_what_another_device_added_to_it() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = with_a_part_that_is_not_full_before_the_last(cast);
        // Messages are kept a day. TWO DAYS ON ANOTHER DEVICE OF THE PERSON'S, WHICH HAS NOT SEEN THE THIRD
        // PART, ADDS A LINE TO THE SECOND.
        me.set_history(minute(20), &team, "general", 1);
        let later = minute(20) + 2 * DAY_MS;
        world.rewrite_part(cast.me, &team, 1, |stored| {
            stored
                .entries
                .push(entry("late", "general", later, "Late", &[]))
        });
        // THE PERSON FREES THE SPACE on this device, which has not looked since: the second part is stored
        // again without its old line, AND WITH THE LINE THE OTHER DEVICE ADDED.
        me.clock(later);
        let _: String = me.call("free_space", (team.clone(), "general".to_string()));
        assert_eq!(stored_in_part(&world, cast.me, &team, 1), all(&["Late"]));
    });
}

#[test]
fn space_freed_in_such_a_part_of_the_file_for_one_teammate_leaves_what_another_device_added_to_it()
{
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // THE PERSON WROTE TO BOBBY until their file for him had a second part. THEN THE FIRST WAS STORED
        // AGAIN WITH ITS FIRST LINE ALONE (a storing that came late): it is not full, and the second is
        // after it. This device looked.
        two_parts_for(&world, &me, &team, cast.bobby);
        world.rewrite_direct_part(cast.me, cast.bobby, &team, 0, |stored| {
            stored.entries.truncate(1)
        });
        me.refresh(&team);
        // Messages are kept a day. TWO DAYS ON ANOTHER DEVICE OF THE PERSON'S ADDS A LINE TO THE FIRST PART.
        me.set_history(minute(20), &team, &alone(cast.bobby), 1);
        let later = minute(20) + 2 * DAY_MS;
        world.rewrite_direct_part(cast.me, cast.bobby, &team, 0, |stored| {
            stored.entries.push(entry("late", "", later, "Late", &[]))
        });
        // THE PERSON FREES THE SPACE on this device: the first part is stored again without its old line,
        // AND WITH THE LINE THE OTHER DEVICE ADDED.
        me.clock(later);
        let _: String = me.call("free_space", (team.clone(), alone(cast.bobby)));
        assert_eq!(
            stored_words_alone(&world, cast.me, cast.bobby, &team),
            all(&["Late"])
        );
    });
}

#[test]
fn a_line_written_after_the_last_part_was_undone_leaves_what_another_device_added_to_the_one_before(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = with_a_part_that_is_not_full_before_the_last(cast);
        // THE NETWORK UNDOES THE STORING THAT BEGAN THE THIRD PART: it is there no more. And another
        // device of the person's, which had not seen it, adds a line to the second.
        let third = (cast.me.to_string(), format!("t/{team}/2"));
        world.shared(|world| world.files.remove(&third));
        world.rewrite_part(cast.me, &team, 1, |stored| {
            stored.entries.push(short(cast.me, 4, "Late"))
        });
        // THE PERSON WRITES on this device, which has not looked since. The second part is the last now:
        // IT IS ASKED ABOUT BEFORE IT IS ADDED TO, and the other device's line stays.
        me.write(minute(20), &team, "general", says("Four"));
        assert_eq!(
            stored_in_part(&world, cast.me, &team, 1),
            all(&["One", "Late", "Four"])
        );
    });
}

// ---- a storing keeps the lines this instance stored itself and the part it fetches lacks ----

/// WHERE A LINE IS WRITTEN in these scenes: in the team's first channel (it goes to the writer's own
/// file of the team), or to one teammate alone (it goes to the writer's file for them). Each scene is
/// played in both.
#[derive(Clone, Copy)]
enum Where {
    Channel,
    Alone,
}
impl Where {
    /// The conversation, as the one who writes with `peer` in it names it.
    fn conversation(self, peer: &str) -> String {
        match self {
            Where::Channel => "general".to_string(),
            Where::Alone => alone(peer),
        }
    }
    /// Where part `n` of the file is stored that `writer`'s lines go to.
    fn part(self, writer: &str, peer: &str, team: &str, n: usize) -> (String, String) {
        let path = match self {
            Where::Channel => format!("t/{team}/{n}"),
            Where::Alone => format!("d/{team}/{peer}/{n}"),
        };
        (writer.to_string(), path)
    }
    /// THE FIRST WORD OF EACH MESSAGE that part holds as it is stored, in the part's order. (Read by
    /// the test's pen, which stores a part again: the bytes that were found are put back after it, so
    /// the file is as it was.)
    fn stored(self, world: &World, writer: &str, peer: &str, team: &str, n: usize) -> Vec<String> {
        let place = self.part(writer, peer, team, n);
        let bytes = world.shared(|world| world.files[&place].clone());
        let mut entries = Vec::new();
        match self {
            Where::Channel => world.rewrite_part(writer, team, n, |stored| {
                entries = stored.entries.clone();
            }),
            Where::Alone => world.rewrite_direct_part(writer, peer, team, n, |stored| {
                entries = stored.entries.clone();
            }),
        }
        undo(world, &place, &bytes);
        entries
            .iter()
            .filter(|entry| entry.kind == TEXT)
            .filter_map(|entry| entry.text.split(' ').next().map(str::to_string))
            .collect()
    }
}

fn in_both(play: impl Fn(&Cast, Where)) {
    each(|cast| {
        play(cast, Where::Channel);
        play(cast, Where::Alone);
    })
}

/// The bytes that are stored at `place`.
fn bytes_at(world: &World, place: &(String, String)) -> Vec<u8> {
    world.shared(|world| world.files[place].clone())
}

/// THE NETWORK UNDOES STORINGS: what is stored at `place` is these bytes again.
fn undo(world: &World, place: &(String, String), bytes: &[u8]) {
    world.shared(|world| world.store_file(&place.0, &place.1, bytes.to_vec()));
}

#[test]
fn a_line_whose_storing_the_network_undid_is_stored_again_with_the_persons_next_line() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        let place = at.part(cast.me, cast.bobby, &team, 0);
        let stored = || at.stored(&world, cast.me, cast.bobby, &team, 0);
        me.write(minute(1), &team, &conversation, says("Base"));
        let before = bytes_at(&world, &place);

        // THE PERSON WRITES A LINE: it is stored, and answered. THE NETWORK UNDOES THAT STORING, and they
        // write again before it is stored anew: the part the second storing fetches is WITHOUT the line.
        // IT IS PUT BACK, and stored with the new one.
        me.write(minute(2), &team, &conversation, says("One"));
        undo(&world, &place, &before);
        me.write(minute(3), &team, &conversation, says("Two"));
        assert_eq!(stored(), ["Base", "One", "Two"]);

        // BOTH ARE UNDONE. What was put back before is put back again, with what was stored since.
        undo(&world, &place, &before);
        me.write(minute(4), &team, &conversation, says("Three"));
        assert_eq!(stored(), ["Base", "One", "Two", "Three"]);
    });
}

#[test]
fn a_line_that_an_earlier_storing_wrote_over_when_it_was_applied_again_is_stored_again() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        let place = at.part(cast.me, cast.bobby, &team, 0);
        me.write(minute(1), &team, &conversation, says("Base"));
        // THE PERSON WRITES TWO LINES. The network undoes both storings and applies the first again:
        // the part is as the first left it, WITHOUT THE SECOND LINE.
        me.write(minute(2), &team, &conversation, says("One"));
        let with_one = bytes_at(&world, &place);
        me.write(minute(3), &team, &conversation, says("Two"));
        undo(&world, &place, &with_one);
        // THE APP LOOKS: what is held is what the folder has, and the second line is shown no more. THE
        // PERSON'S NEXT LINE IS STORED WITH IT.
        me.refresh(&team);
        me.write(minute(4), &team, &conversation, says("Three"));
        assert_eq!(
            at.stored(&world, cast.me, cast.bobby, &team, 0),
            ["Base", "One", "Two", "Three"]
        );
    });
}

#[test]
fn a_line_another_device_of_the_persons_freed_is_not_put_back() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        // THE PERSON WROTE A LINE WITH A PICTURE on this device, and said that messages are kept a day.
        // Two days on ANOTHER DEVICE OF THEIRS FREES THE SPACE: the line is in the file no more.
        me.write(minute(1), &team, &conversation, old_picture());
        me.set_history(minute(2), &team, &conversation, 1);
        let later = minute(2) + 2 * DAY_MS;
        let other = world.device_named(cast.me, "another");
        other.clock(later);
        let _: String = other.call("free_space", (team.clone(), conversation.clone()));

        // THIS DEVICE WRITES AGAIN: the part it fetches lacks the old line, which this device stored
        // itself. IT IS PAST ITS LIMIT, and stays out.
        me.write(later, &team, &conversation, says("New"));
        assert_eq!(at.stored(&world, cast.me, cast.bobby, &team, 0), ["New"]);
    });
}

#[test]
fn what_another_device_of_the_persons_stored_is_not_put_back_by_this_one() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        let place = at.part(cast.me, cast.bobby, &team, 0);
        me.write(minute(1), &team, &conversation, says("Mine"));
        let before = bytes_at(&world, &place);
        // ANOTHER DEVICE OF THE PERSON'S WRITES A LINE; this one writes after it, into the same part.
        let other = world.device_named(cast.me, "another");
        other.write(minute(2), &team, &conversation, says("Theirs"));
        me.write(minute(3), &team, &conversation, says("More"));

        // THE NETWORK UNDOES BOTH STORINGS, and this device writes again. WHAT IT STORED ITSELF IS PUT
        // BACK; what the other device stored is that device's to put back.
        undo(&world, &place, &before);
        me.write(minute(4), &team, &conversation, says("Last"));
        assert_eq!(
            at.stored(&world, cast.me, cast.bobby, &team, 0),
            ["Mine", "More", "Last"]
        );
    });
}

#[test]
fn space_freed_after_the_network_undid_a_storing_leaves_the_line_that_storing_held() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        let place = at.part(cast.me, cast.bobby, &team, 0);
        let stored = || at.stored(&world, cast.me, cast.bobby, &team, 0);
        me.write(minute(1), &team, &conversation, old_picture());
        me.set_history(minute(2), &team, &conversation, 1);
        let later = minute(2) + 2 * DAY_MS;
        let before = bytes_at(&world, &place);

        // TWO DAYS ON THE PERSON WRITES A LINE, and the network undoes its storing. THEY FREE THE SPACE:
        // the part is stored again without the old line, AND WITH THE LINE THE UNDONE STORING HELD.
        me.write(later, &team, &conversation, says("One"));
        undo(&world, &place, &before);
        let _: String = me.call("free_space", (team.clone(), conversation.clone()));
        assert_eq!(stored(), ["One"]);

        // THE NETWORK UNDOES THE FREEING TOO: the old line is in the part again. The person writes. Of
        // what this device remembers only what it freed is forgotten: THE LINE IS PUT BACK ONCE MORE.
        undo(&world, &place, &before);
        me.write(later + 60_000, &team, &conversation, says("Two"));
        assert_eq!(stored(), ["Old", "One", "Two"]);
    });
}

#[test]
fn a_line_the_person_freed_on_this_device_is_not_put_back_when_the_limit_proves_longer() {
    in_both(|cast, at| {
        // (Here the one who writes is bobby. The limit is set by the person who made the team: of its
        // first channel it is theirs alone to set, and of a conversation of two it is either's.)
        let Scene {
            world,
            me,
            bobby,
            team,
        } = garden(cast);
        let (theirs, mine) = (at.conversation(cast.me), at.conversation(cast.bobby));
        bobby.write(minute(1), &team, &theirs, old_picture());
        me.set_history(minute(2), &team, &mine, 1);
        bobby.refresh(&team);
        // A MINUTE ON THE LIMIT IS MADE THIRTY DAYS. Bobby's device does not look. Two days on bobby
        // frees the space under the limit the device knows, a day: the old line goes, with its picture.
        me.set_history(minute(3), &team, &mine, 30);
        let later = minute(2) + 2 * DAY_MS;
        bobby.clock(later);
        let _: String = bobby.call("free_space", (team.clone(), theirs.clone()));

        // THE DEVICE LOOKS: the limit was made longer before the line was past it. Bobby writes. The part
        // lacks the old line, which this device stored and which is past no limit now: IT WAS FREED HERE,
        // AND IS NOT PUT BACK.
        bobby.refresh(&team);
        bobby.write(later + 60_000, &team, &theirs, says("New"));
        assert_eq!(at.stored(&world, cast.bobby, cast.me, &team, 0), ["New"]);
    });
}

#[test]
fn what_was_stored_into_a_part_is_not_put_into_the_part_after_it() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        let second = at.part(cast.me, cast.bobby, &team, 1);
        // THE PERSON WRITES UNTIL THEIR FILE HAS A SECOND PART: the first is full, and the line written
        // last began the next.
        let mut written = Vec::new();
        while !world.shared(|world| world.files.contains_key(&second)) {
            assert!(written.len() < 8, "no part was ever full");
            let word = format!("Long-{}", written.len());
            let at_ms = minute(1 + written.len() as u64);
            me.write(at_ms, &team, &conversation, long(&word));
            written.push(word);
        }
        // THE SECOND PART HOLDS THAT LINE ALONE: what this device stored into the first is let go.
        assert_eq!(
            at.stored(&world, cast.me, cast.bobby, &team, 1),
            written[written.len() - 1..]
        );
    });
}

#[test]
fn what_is_remembered_of_one_file_is_not_put_into_another() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // THE PERSON WRITES IN A CHANNEL, TO BOBBY ALONE AND TO CAROL ALONE: three files of theirs.
        let files = [
            (Where::Channel, cast.bobby, "G"),
            (Where::Alone, cast.bobby, "B"),
            (Where::Alone, cast.carol, "C"),
        ];
        let write = |minutes: u64, n: usize| {
            for (i, (at, peer, letter)) in files.iter().enumerate() {
                let (at_ms, words) = (minute(minutes + i as u64), says(&format!("{letter}{n}")));
                me.write(at_ms, &team, &at.conversation(peer), words);
            }
        };
        write(1, 0);
        let before = files.map(|(at, peer, _)| {
            let place = at.part(cast.me, peer, &team, 0);
            (bytes_at(&world, &place), place)
        });
        // They write in each once more, AND THE NETWORK UNDOES THE THREE STORINGS. They write in each
        // again: EACH FILE HAS ITS OWN LINE BACK, and no other's.
        write(4, 1);
        for (bytes, place) in &before {
            undo(&world, place, bytes);
        }
        write(7, 2);
        assert_eq!(
            files.map(|(at, peer, _)| at.stored(&world, cast.me, peer, &team, 0)),
            [["G0", "G1", "G2"], ["B0", "B1", "B2"], ["C0", "C1", "C2"]]
        );
    });
}

#[test]
fn a_change_of_the_limit_whose_storing_the_network_undid_is_not_put_back() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        let place = at.part(cast.me, cast.bobby, &team, 0);
        me.write(minute(1), &team, &conversation, says("Base"));
        let before = bytes_at(&world, &place);
        // THE PERSON SAYS THAT MESSAGES ARE KEPT A DAY: it is stored, and answered. THE NETWORK UNDOES THAT
        // STORING, and the app looks: the conversation is shown without a limit.
        me.set_history(minute(2), &team, &conversation, 1);
        undo(&world, &place, &before);
        me.refresh(&team);

        // TWO DAYS ON THEY WRITE. THE CHANGE OF THE LIMIT IS NOT PUT BACK WITH THE LINE: it would count
        // from two days ago, and the first line would be past it at once, for everybody.
        me.write(minute(2) + 2 * DAY_MS, &team, &conversation, says("New"));
        let days = me
            .call::<_, History>("history", (team.clone(), conversation.clone()))
            .days;
        assert_eq!(
            (shown(&me, &team, &conversation), days),
            (Ok(texts(&["Base", "New"])), 0)
        );
    });
}

#[test]
fn a_storing_under_way_when_another_account_signed_in_is_given_nothing_that_account_stored() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        me.write(minute(1), &team, "general", says("Mine"));
        // THE PERSON WRITES AGAIN, and Files has not said yet which part their file ends in…
        let send = |words: &str| psio::to_pssz(&(team.clone(), "general".to_string(), says(words)));
        let (second, theirs) = (send("Second"), send("Theirs"));
        let bobby = cast.bobby;
        me.on(move |host| {
            host.park = Some(("ipfs", "app_id_of"));
            host.begin("send", second);
            // …WHEN BOBBY SIGNS IN TO THE INSTANCE AND WRITES in the same channel: his line is stored into
            // his own file, and remembered for him. Then Files answers the person's storing.
            host.sign_in(bobby);
            host.begin("send", theirs);
            host.release();
        });
        // WHAT THE PERSON'S STORING STORES HAS NOTHING OF BOBBY'S IN IT. (Where a host puts a write that
        // comes after the sign-in is the host's affair. The played one puts it in the files of whoever is
        // signed in then: the part is read where it lies, as the person's plugin sealed it.)
        let late = bytes_at(&world, &(cast.bobby.to_string(), format!("t/{team}/0")));
        let context = format!("teams/1/file/{team}/{}/0", cast.me);
        let stored =
            teams_client_plugin::open_with(&world.secret_of(cast.me, &team), &context, &late)
                .and_then(|plain| psio::from_pssz::<Stored>(&plain).ok())
                .map(|stored| first_words(&stored.entries));
        assert_eq!(stored, Some(all(&["Mine", "Second"])));
    });
}

#[test]
fn the_persons_folder_for_a_teammate_that_has_no_first_part_is_listed_once_and_again_when_its_id_is_another(
) {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // THE PERSON WROTE TO BOBBY until their file for him had a second part. THE NETWORK UNDID THE
        // STORINGS OF THE FIRST PART: it is in Files no more, and the second is.
        let written = two_parts_for(&world, &me, &team, cast.bobby);
        let place = (cast.me.to_string(), format!("d/{team}/{}/0", cast.bobby));
        let first = bytes_at(&world, &place);
        assert!(world.shared(|world| world.files.remove(&place)).is_some());
        let question = conversations(cast.me, &[cast.bobby, cast.carol]);
        let mine = format!("{} d/T/{}", cast.me, cast.bobby);
        // (A look: what Files is asked of the conversations with one teammate, and what is shown then.)
        let look = || {
            let asked = world.asked();
            me.refresh(&team);
            (
                asked_of(&world, asked, &team, "d/"),
                said_alone(&me, &team, cast.bobby),
            )
        };

        // THE FIRST LOOK LISTS THE FOLDER (its id is not known after a storing): a part 1 and no part 0 is
        // a file of no parts. Nothing is read, and nothing is shown.
        assert_eq!(
            look(),
            (vec![question.clone(), format!("list {mine}")], vec![])
        );
        // THE SECOND LOOK ASKS THE ONE QUESTION AND NO MORE: the folder has the id it was listed under, and
        // is not listed again.
        assert_eq!(look(), (vec![question.clone()], vec![]));

        // THE NETWORK APPLIES THE STORING OF THE FIRST PART AGAIN: the folder has another id. IT IS LISTED
        // AGAIN, both parts are read (nothing of the file was held), and what the person wrote is shown.
        undo(&world, &place, &first);
        assert_eq!(
            look(),
            (
                vec![
                    question,
                    format!("list {mine}"),
                    format!("read {mine}/0"),
                    format!("read {mine}/1")
                ],
                written
            )
        );
    });
}

#[test]
fn a_freeing_asks_for_the_list_of_the_files_folder_and_stores_the_part_it_changed_and_no_more() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        // THE PERSON WROTE until the file had a second part: the first is full.
        let second = at.part(cast.me, cast.bobby, &team, 1);
        let mut lines = 0;
        while !world.shared(|world| world.files.contains_key(&second)) {
            assert!(lines < 8, "no part was ever full");
            let word = format!("Long-{lines}");
            me.write(minute(1 + lines), &team, &conversation, long(&word));
            lines += 1;
        }
        // Messages are kept a day. TWO DAYS ON THEY WRITE A LINE: it goes to the second part, and that
        // storing leaves out what the part held past the limit. The first part is as it was.
        me.set_history(minute(20), &team, &conversation, 1);
        me.write(minute(20) + 2 * DAY_MS, &team, &conversation, says("New"));
        assert_eq!(at.stored(&world, cast.me, cast.bobby, &team, 1), ["New"]);

        // THE PERSON FREES THE SPACE. ONE LIST OF THE FILE'S FOLDER says that each part is as it is held:
        // no part is read. THE ONE PART THAT HOLDS SOMETHING PAST THE LIMIT IS STORED AGAIN; the other is
        // not, and nothing else is asked about the file.
        let (folder, under) = match at {
            Where::Channel => (format!("{} t/T", cast.me), "t/"),
            Where::Alone => (format!("{} d/T/{}", cast.me, cast.bobby), "d/"),
        };
        let asked = world.asked();
        let _: String = me.call("free_space", (team.clone(), conversation.clone()));
        assert_eq!(
            asked_of(&world, asked, &team, under),
            [format!("list {folder}"), format!("write {folder}/0")]
        );
    });
}

#[test]
fn a_start_holds_that_the_persons_folder_for_a_teammate_had_no_first_part_and_lists_nothing() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // THE PERSON WROTE TO BOBBY until their file for him had a second part; THE NETWORK UNDID THE
        // STORINGS OF THE FIRST PART; and this device looked: the folder was listed, and has no part 0.
        two_parts_for(&world, &me, &team, cast.bobby);
        let place = (cast.me.to_string(), format!("d/{team}/{}/0", cast.bobby));
        assert!(world.shared(|world| world.files.remove(&place)).is_some());
        me.refresh(&team);

        // STARTED AGAIN: the device kept that the folder had no first part under this id. ONE QUESTION,
        // and nothing is listed; nothing is shown.
        let asked = world.asked();
        let me = again(&world, me);
        assert_eq!(
            (
                said_alone(&me, &team, cast.bobby),
                asked_of(&world, asked, &team, "d/")
            ),
            (vec![], vec![every_conversation(cast)])
        );
        // THE LOOK AFTER THE START: the one question again, and no more.
        let asked = world.asked();
        me.refresh(&team);
        assert_eq!(
            asked_of(&world, asked, &team, "d/"),
            [conversations(cast.me, &[cast.bobby, cast.carol])]
        );
    });
}

#[test]
fn a_message_sent_while_a_change_of_the_limit_is_being_stored_leaves_the_change() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        me.write(minute(1), &team, &conversation, says("First"));

        // THE PERSON SAYS THAT MESSAGES ARE KEPT A DAY, and the storing is under way: Files does not have
        // it yet. THEY WRITE before that write is answered. Then it is answered.
        me.clock(minute(2));
        let keep = psio::to_pssz(&(team.clone(), conversation.clone(), 1u32));
        let send = psio::to_pssz(&(team.clone(), conversation.clone(), says("Second")));
        let (kept, sent) = me.on(move |host| {
            host.hold_store = true;
            let kept = host.begin("set_history", keep);
            let sent = host.begin("send", send);
            host.store_held();
            (went_well(host, kept), went_well(host, sent))
        });
        // BOTH ARE STORED: the message's storing looked at the part only when its turn came, and found the
        // change in it. (A LINE that a storing wrote over is put back by the next; A CHANGE OF THE LIMIT IS
        // NOT, so the turn alone keeps it: read before its turn, the part would have been stored with the
        // message and without the change.)
        let days = me
            .call::<_, History>("history", (team.clone(), conversation.clone()))
            .days;
        assert_eq!(
            (
                kept,
                sent,
                days,
                at.stored(&world, cast.me, cast.bobby, &team, 0)
            ),
            (true, true, 1, texts(&["First", "Second"]))
        );
    });
}

#[test]
fn space_freed_while_a_change_of_the_limit_is_being_stored_leaves_the_change() {
    in_both(|cast, at| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let conversation = at.conversation(cast.bobby);
        // (A line with a picture: a storing does not leave it out by itself, only a freeing takes it.)
        me.write(minute(1), &team, &conversation, old_picture());

        // Two days on THE PERSON SAYS THAT MESSAGES ARE KEPT A DAY, and the storing is under way: Files
        // does not have it yet. THEY FREE THE SPACE before that write is answered. Then it is answered.
        me.clock(minute(1) + 2 * DAY_MS);
        let keep = psio::to_pssz(&(team.clone(), conversation.clone(), 1u32));
        let free = psio::to_pssz(&(team.clone(), conversation.clone()));
        let (kept, freed) = me.on(move |host| {
            host.hold_store = true;
            let kept = host.begin("set_history", keep);
            let freed = host.begin("free_space", free);
            host.store_held();
            (went_well(host, kept), went_well(host, freed))
        });
        // THE FREEING LOOKED AT THE LIMIT AND AT THE FILE ONLY WHEN ITS TURN CAME: messages are kept a
        // day by then, the line is past that and is taken out, and the part is stored WITH THE CHANGE.
        // (Having looked up the limit before its turn, it would have taken nothing out. Having read the
        // part before its turn, it would have stored it without the change, which no storing puts back:
        // a day said, and every message kept.)
        let days = me
            .call::<_, History>("history", (team.clone(), conversation.clone()))
            .days;
        assert_eq!(
            (
                kept,
                freed,
                days,
                at.stored(&world, cast.me, cast.bobby, &team, 0)
            ),
            (true, true, 1, texts(&[]))
        );
    });
}
