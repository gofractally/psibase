//! THE TESTS' OWN PEN: letters that say the time and have the id a test
//! gives them, sealed as Mail seals them and put where Mail finds them;
//! and the casts every test is played by.

use super::{Person, World, APP, CHAIN};
use mail_client_plugin::api::{Letter, Outbox, ID_LEN, OWN_KEY};
use mail_client_plugin::letters;

/// A name that does not fit its number (a hashed account), and one of the
/// same length that is read back from its number.
pub const HASHED: &str = "tkbznonku";
pub const READABLE: &str = "tkaghnhqw";

/// Who plays: `alice` writes, `bob` is written to and reads, `carol` is a third.
#[derive(Clone, Copy)]
pub struct Cast {
    pub alice: &'static str,
    pub bob: &'static str,
    pub carol: &'static str,
}

/// EVERY TEST IS PLAYED BY EACH CAST: short names; a hashed sender and a
/// readable reader; a hashed reader (and a long hashed third).
pub fn casts() -> [Cast; 3] {
    use psibase_client_plugin::names::AccountNumber;
    let hashed = |name: &str| AccountNumber::from_text(name).unwrap().is_hashed();
    assert!(hashed(HASHED) && !hashed(READABLE) && hashed("a-long-name-of-somebody1"));
    [
        Cast {
            alice: "alice",
            bob: "bob",
            carol: "carol",
        },
        Cast {
            alice: HASHED,
            bob: READABLE,
            carol: "carol",
        },
        Cast {
            alice: READABLE,
            bob: HASHED,
            carol: "a-long-name-of-somebody1",
        },
    ]
}

/// 14 November 2023, 22:13:20 UTC, in milliseconds.
pub const THEN_MS: u64 = 1_700_000_000_000;
/// The same in seconds.
pub const THEN: u32 = 1_700_000_000;

/// An id whose first three bytes are `first` and that is no other letter's (`n`).
pub fn id(first: [u8; 3], n: u8) -> Vec<u8> {
    let mut id = vec![n; ID_LEN];
    id[..3].copy_from_slice(&first);
    id
}

pub fn letter(from: &str, to: &str, id: Vec<u8>, time_ms: u64, subject: &str) -> Letter {
    Letter {
        id,
        from: from.into(),
        to: to.into(),
        subject: subject.into(),
        body: format!("The body of {subject}."),
        time_ms,
        in_reply_to: None,
    }
}

/// The path, in a sender's files, of the FIRST PART of the letters for `to` (the folder is named from the
/// account's number).
pub fn file_for(to: &str) -> String {
    mail_client_plugin::api::part_path(to, 0).unwrap()
}

/// The path of part `n` of them.
pub fn part_for(to: &str, n: u32) -> String {
    mail_client_plugin::api::part_path(to, n).unwrap()
}

/// `from`'s folder for `to` holds exactly these letters in ONE part (part 0), sealed as Mail seals
/// them, and the chain has the pair's notice.
pub fn put(world: &mut World, from: &str, to: &str, letters_: &[Letter]) {
    let (writer, reader) = (Person::new(from), Person::new(to));
    let mut outbox = Outbox::default();
    for (n, letter) in letters_.iter().enumerate() {
        let n = n as u8;
        outbox.letters.push(
            letters::seal(
                letter,
                &CHAIN,
                APP,
                &reader.receiver_key(),
                &writer.own_key(OWN_KEY),
                &[n.wrapping_mul(2).wrapping_add(21); 32],
                &[n.wrapping_mul(2).wrapping_add(22); 32],
            )
            .unwrap(),
        );
    }
    world
        .files
        .insert((from.to_string(), file_for(to)), psio::to_pssz(&outbox));
    world.notices.insert((to.to_string(), from.to_string()));
}

/// `from`'s PART `n` for `to` holds exactly these letters, sealed as Mail seals them, and the chain has
/// the pair's notice. `salt` (1 to 200) makes the boxes' one-time keys this sender's own; a letter at the
/// same place of the same part is sealed to the same bytes each time.
pub fn put_part(world: &mut World, from: &str, to: &str, n: u32, letters_: &[Letter], salt: u8) {
    let (writer, reader) = (Person::new(from), Person::new(to));
    let mut outbox = Outbox::default();
    for (at, letter) in letters_.iter().enumerate() {
        let seed = |kind: u8| {
            let mut seed = [salt; 32];
            seed[1] = n as u8;
            seed[2] = at as u8;
            seed[3] = kind;
            seed
        };
        outbox.letters.push(
            letters::seal(
                letter,
                &CHAIN,
                APP,
                &reader.receiver_key(),
                &writer.own_key(OWN_KEY),
                &seed(1),
                &seed(2),
            )
            .unwrap(),
        );
    }
    world
        .files
        .insert((from.to_string(), part_for(to, n)), psio::to_pssz(&outbox));
    world.notices.insert((to.to_string(), from.to_string()));
}

pub fn hex(id: &[u8]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// How often `user`'s vault was asked about BOXES (`app_decap`): what a letter that is new costs.
pub fn box_asks(world: &World, user: &str) -> usize {
    world.count(&format!("vault {user} ")) - store_asks(world, user)
}

/// How often `user`'s vault sealed or opened the DEVICE'S STORE: once for a start of the plugin.
pub fn store_asks(world: &World, user: &str) -> usize {
    world.count(&format!("vault {user} seal")) + world.count(&format!("vault {user} open"))
}

/// How often the service was asked who left a notice: once for a read of the inbox.
pub fn reads(world: &World) -> usize {
    world.count("query query { notices(")
}
