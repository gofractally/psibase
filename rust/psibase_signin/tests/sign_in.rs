//! The sign-in rules held to `vectors/sign-in.json`, which another program
//! wrote (`vectors/make-vectors.py`: Python's own scrypt, HMAC and NFKC),
//! and to what the crate's first lines say of a record and of wrong tries.

use psibase_signin::{
    one_try, stretch, token_key, wait_after, Answer, Checked, Error, HostData, PasswordRecord,
    RecordKey, WrongTries, FREE_TRIES, LONGEST_WAIT, SCRYPT_LOG_N, SCRYPT_P, SCRYPT_R, VERSION,
};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("../vectors/sign-in.json")).unwrap()
}

fn unhex(value: &Value) -> Vec<u8> {
    let text = value.as_str().expect("a string of hex");
    assert!(text.len() % 2 == 0, "{text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

fn fixed<const N: usize>(value: &Value) -> [u8; N] {
    unhex(value).try_into().expect("the length")
}

fn list<'a>(vectors: &'a Value, name: &str) -> &'a Vec<Value> {
    vectors[name].as_array().expect(name)
}

/// An account's number, as every other program computes it from its name
fn number(name: &Value) -> u64 {
    psibase_names::account_number_from_str(name.as_str().unwrap())
}

/// The record of the vectors' `at`-th case, as this crate makes it, with
/// its key and the account and stretched password it was made of
fn record_of(vectors: &Value, at: usize) -> (RecordKey, u64, [u8; 32], PasswordRecord) {
    let case = &list(vectors, "records")[at];
    let key = RecordKey::of(&fixed(&case["secret"]));
    let account = number(&case["account"]);
    let stretched = fixed(&case["stretched"]);
    let record = key.record(account, &stretched);
    (key, account, stretched, record)
}

#[test]
fn a_password_is_stretched_as_the_vectors_say() {
    let vectors = vectors();
    let cost = &vectors["scrypt"];
    assert_eq!(cost["log_n"], SCRYPT_LOG_N);
    assert_eq!(cost["r"], SCRYPT_R);
    assert_eq!(cost["p"], SCRYPT_P);
    assert_eq!(cost["length"], 32);

    let mut seen = Vec::new();
    let mut typed_otherwise = 0;
    for case in list(&vectors, "stretched") {
        let name = case["name"].as_str().unwrap();
        // (the number the chain packs for the name: the salt's last part)
        let account = number(&case["account"]);
        assert_eq!(
            account.to_le_bytes().to_vec(),
            unhex(&case["account_number"]),
            "{name}"
        );
        let password = String::from_utf8(unhex(&case["password"])).expect(name);
        let stretched = stretch(&password, &fixed(&case["chain"]), account);
        assert_eq!(stretched.to_vec(), unhex(&case["stretched"]), "{name}");
        seen.push(stretched);

        // The crate takes the NFKC form and normalizes nothing: a vector
        // that was typed otherwise says both, so that a client is held
        // to the step this crate leaves to it.
        if !case["typed"].is_null() {
            typed_otherwise += 1;
            assert_ne!(unhex(&case["typed"]), password.as_bytes(), "{name}");
            assert!(!password.is_ascii(), "{name}");
        }
    }
    assert_eq!(seen.len(), 3);
    assert_eq!(
        typed_otherwise, 1,
        "one vector whose password has an accent"
    );
    // one password on one chain is two values for two accounts, and one
    // account's is another value on another chain
    assert_ne!(seen[0], seen[1]);
    assert_ne!(seen[0], seen[2]);
}

#[test]
fn the_keys_of_a_secret_are_the_vectors() {
    let vectors = vectors();
    let keys = list(&vectors, "keys");
    assert_eq!(keys.len(), 2);
    for case in keys {
        let secret = fixed(&case["secret"]);
        assert_eq!(token_key(&secret).to_vec(), unhex(&case["token_key"]));
        assert_eq!(RecordKey::of(&secret).id().to_vec(), unhex(&case["key"]));
    }
    // two providers: two names for their keys, two keys for their tokens
    assert_ne!(keys[0]["key"], keys[1]["key"]);
    assert_ne!(keys[0]["token_key"], keys[1]["token_key"]);
}

/// The bytes auth-any keeps. With no password: bytes that are not empty,
/// since auth-any keeps no empty host data and these must make a row. With
/// a record: what stands before it, then its key and its mac as they are.
#[test]
fn host_data_packs_as_the_vectors_say() {
    let vectors = vectors();
    let none = HostData::with_no_password();
    assert_eq!(none.version, VERSION);
    assert_eq!(none.packed(), unhex(&vectors["host_data_with_no_password"]));
    assert!(!none.packed().is_empty());

    let record = PasswordRecord {
        key: [0x11; 8],
        mac: [0x22; 32],
    };
    let mut packed = unhex(&vectors["host_data_before_a_record"]);
    packed.extend_from_slice(&record.key);
    packed.extend_from_slice(&record.mac);
    let data = HostData::with_password(record);
    assert_eq!(data.version, VERSION);
    assert_eq!(data.packed(), packed);
}

/// The most bytes `auth-any` keeps for an account (its `MAX_HOST_DATA`): the
/// cap [`HostData`] declares, so that its width is settled for as long as
/// the type lives and members can follow `password`.
const MOST_A_ROW_HOLDS: usize = 2048;

/// A passkey as a later revision of the host data may hold one: its id (up
/// to 1,023 bytes) and its public key
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct Passkey {
    #[psio(max = 1023)]
    id: Vec<u8>,
    #[psio(max = 91)]
    key: Vec<u8>,
}

/// [`HostData`] as a later revision of this crate may declare it: one more
/// optional member after `password`, under the same cap
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[pssz(max_dynamic_data = 2048)]
struct LaterHostData {
    version: u8,
    password: Option<PasswordRecord>,
    passkey: Option<Passkey>,
}

/// THE ROOM TO GROW. Host data that a chain holds is read for as long as
/// the chain lives, and the format fixes the width of a record's header
/// and offsets for the life of its type, from the type's largest size. So
/// the type declares its largest size now: the most `auth-any` keeps. A
/// later member, here a passkey's id and key of more than a thousand
/// bytes, is then passed over by today's reader, and the later type reads
/// what today's writes.
/// (The fault: no cap declared. The type's largest size was 44 bytes, its
/// width one byte, and a member that takes it past 255 bytes makes a type
/// that reads none of the host data written before.)
#[test]
fn host_data_has_room_for_a_later_member() {
    use psio::pssz::PsszPack;
    assert_eq!(
        <HostData as PsszPack<psio::Pssz>>::MAX_DYNAMIC_DATA,
        Some(MOST_A_ROW_HOLDS)
    );
    let vectors = vectors();
    let (_, _, _, record) = record_of(&vectors, 0);
    let passkey = Passkey {
        id: vec![0x33; 1023],
        key: vec![0x44; 91],
    };

    // A LATER WRITER, TODAY'S READER: the member is passed over
    for password in [None, Some(record.clone())] {
        let later = LaterHostData {
            version: VERSION,
            password: password.clone(),
            passkey: Some(passkey.clone()),
        };
        let bytes = psio::to_pssz(&later);
        assert!(bytes.len() > 1100, "{} bytes", bytes.len());
        let read = HostData {
            version: VERSION,
            password,
        };
        assert_eq!(HostData::unpacked(&bytes), Ok(read));
    }

    // TODAY'S WRITER, A LATER READER: both byte strings of today, and a
    // later writer with nothing more to say writes those bytes
    for data in [
        HostData::with_no_password(),
        HostData::with_password(record),
    ] {
        let read: LaterHostData = psio::from_pssz(&data.packed()).expect("read by the later type");
        let same = LaterHostData {
            version: VERSION,
            password: data.password.clone(),
            passkey: None,
        };
        assert_eq!(read, same);
        assert_eq!(psio::to_pssz(&read), data.packed());
    }
}

/// HOST DATA IS AT MOST WHAT `auth-any` KEEPS: bytes of exactly that size
/// are host data, whatever later member fills them, and one byte more is
/// neither packed nor read.
#[test]
fn host_data_is_at_most_what_a_row_holds() {
    /// A later revision whose one more member can fill the room
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 2048)]
    struct Filled {
        version: u8,
        password: Option<PasswordRecord>,
        more: Option<Vec<u8>>,
    }
    let vectors = vectors();
    let (_, _, _, record) = record_of(&vectors, 0);
    let filled = |more: usize| Filled {
        version: VERSION,
        password: Some(record.clone()),
        more: Some(vec![0x55; more]),
    };
    let around = psio::to_pssz(&filled(0)).len();
    let most = MOST_A_ROW_HOLDS - around;

    // at the cap: packed, and read by today's type
    let at_the_cap = psio::to_pssz(&filled(most));
    assert_eq!(at_the_cap.len(), MOST_A_ROW_HOLDS);
    assert_eq!(
        HostData::unpacked(&at_the_cap),
        Ok(HostData::with_password(record.clone()))
    );

    // one byte over: the writer refuses it, and a reader handed such
    // bytes (the same frame with one more byte of its last member)
    assert!(psio::try_to_pssz(&filled(most + 1)).is_err());
    let mut over = at_the_cap;
    over.push(0x55);
    assert_eq!(over.len(), MOST_A_ROW_HOLDS + 1);
    assert_eq!(HostData::unpacked(&over), Err(Error::NotHostData));
}

#[test]
fn a_record_and_its_host_data_are_the_vectors() {
    let vectors = vectors();
    let before_the_record = unhex(&vectors["host_data_before_a_record"]);
    assert_eq!(list(&vectors, "records").len(), 3);
    for (at, case) in list(&vectors, "records").iter().enumerate() {
        let (key, account, stretched, record) = record_of(&vectors, at);
        assert_eq!(record.key.to_vec(), unhex(&case["key"]), "record {at}");
        assert_eq!(record.mac.to_vec(), unhex(&case["mac"]), "record {at}");

        // its host data is read back as it was packed, and the password
        // it was made of is the account's
        let data = HostData::with_password(record.clone());
        let mut packed = before_the_record.clone();
        packed.extend_from_slice(&record.key);
        packed.extend_from_slice(&record.mac);
        assert_eq!(data.packed(), packed, "record {at}");
        assert_eq!(HostData::unpacked(&packed), Ok(data.clone()), "record {at}");
        assert_eq!(
            key.check(account, &stretched, &data),
            Checked::Right,
            "record {at}"
        );
    }
}

#[test]
fn two_accounts_with_one_password_have_two_records() {
    let vectors = vectors();
    let (key, alice, stretched, of_alice) = record_of(&vectors, 0);
    let bob = number(&list(&vectors, "records")[1]["account"]);
    assert_ne!(alice, bob);

    // one stretched value (a client that sent alice's for bob): one key,
    // and two macs
    let of_bob = key.record(bob, &stretched);
    assert_eq!(of_alice.key, of_bob.key);
    assert_ne!(of_alice.mac, of_bob.mac);

    // so alice's record, kept as bob's host data, lets nobody in as bob
    let moved = HostData::with_password(of_alice.clone());
    assert_eq!(key.check(alice, &stretched, &moved), Checked::Right);
    assert_eq!(key.check(bob, &stretched, &moved), Checked::Wrong);
    let own = HostData::with_password(of_bob);
    assert_eq!(key.check(bob, &stretched, &own), Checked::Right);
    assert_eq!(key.check(alice, &stretched, &own), Checked::Wrong);
}

#[test]
fn a_record_under_another_key_does_not_match_and_says_another_key() {
    let vectors = vectors();
    let (key, alice, stretched, record) = record_of(&vectors, 0);
    // (the third record: the same account and password, another secret)
    let (other, same_account, same_stretched, of_other) = record_of(&vectors, 2);
    assert_eq!((alice, stretched), (same_account, same_stretched));
    assert_ne!(record.key, of_other.key);
    assert_ne!(record.mac, of_other.mac);

    let data = HostData::with_password(record.clone());
    assert_eq!(other.check(alice, &stretched, &data), Checked::AnotherKey);
    let data_of_other = HostData::with_password(of_other.clone());
    assert_eq!(
        key.check(alice, &stretched, &data_of_other),
        Checked::AnotherKey
    );
    assert_eq!(
        other.check(alice, &stretched, &data_of_other),
        Checked::Right
    );

    // under the right key: one bit of the stretched value, or of the mac
    let mut close = stretched;
    close[31] ^= 1;
    assert_eq!(key.check(alice, &close, &data), Checked::Wrong);
    let mut changed = record.clone();
    changed.mac[0] ^= 0x80;
    let changed = HostData::with_password(changed);
    assert_eq!(key.check(alice, &stretched, &changed), Checked::Wrong);
    // ... and another key's mac under this key's name is a wrong password
    // here, not a way in
    let named_falsely = HostData::with_password(PasswordRecord {
        key: record.key,
        mac: of_other.mac,
    });
    assert_eq!(key.check(alice, &stretched, &named_falsely), Checked::Wrong);
}

#[test]
fn host_data_with_no_password_is_a_row_and_no_way_in() {
    let vectors = vectors();
    let (key, alice, stretched, record) = record_of(&vectors, 0);
    let data = HostData::with_no_password();
    let packed = data.packed();
    assert_eq!(HostData::unpacked(&packed), Ok(data.clone()));
    assert_eq!(key.check(alice, &stretched, &data), Checked::NoPassword);
    assert_eq!(key.check(alice, &[0; 32], &data), Checked::NoPassword);

    // WHAT IS NOT READ: another version, with a record or without, and
    // bytes that are no host data
    for password in [None, Some(record.clone())] {
        let later = HostData {
            version: 2,
            password,
        };
        assert_eq!(
            HostData::unpacked(&later.packed()),
            Err(Error::UnknownVersion(2))
        );
    }
    assert_eq!(HostData::unpacked(&[]), Err(Error::NotHostData));
    assert_eq!(HostData::unpacked(&[0xff; 5]), Err(Error::NotHostData));
    let whole = HostData::with_password(record).packed();
    assert_eq!(
        HostData::unpacked(&whole[..whole.len() - 1]),
        Err(Error::NotHostData)
    );
}

#[test]
fn three_free_then_the_wait_doubles_to_its_cap() {
    assert_eq!(FREE_TRIES, 3);
    assert_eq!(LONGEST_WAIT, 300);
    let waits: Vec<u64> = (0..=14).map(wait_after).collect();
    assert_eq!(
        waits,
        [0, 0, 0, 1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300]
    );
    assert_eq!(wait_after(u32::MAX), 300);

    // The same through tries: each wrong one comes the moment the wait
    // before it is over.
    let mut tries = None;
    let mut now = 1_000;
    let mut waited = Vec::new();
    for count in 1..=14 {
        let (answer, kept) = one_try(tries, now, || Checked::Wrong);
        assert_eq!(answer, Answer::Refused(Checked::Wrong), "try {count}");
        assert_eq!(
            kept,
            Some(WrongTries {
                wrong: count,
                last: now
            })
        );
        tries = kept;
        let wait = kept.unwrap().still_to_wait(now);
        waited.push(wait);
        now += wait;
    }
    assert_eq!(waited, waits[1..]);
}

#[test]
fn nothing_is_looked_at_while_an_account_waits() {
    // five wrong in a row, the last at 1000: four seconds
    let tries = Some(WrongTries {
        wrong: 5,
        last: 1_000,
    });
    for (now, left) in [(1_000, 4), (1_001, 3), (1_003, 1)] {
        let mut looked = false;
        // (a right password is not looked at either)
        let (answer, kept) = one_try(tries, now, || {
            looked = true;
            Checked::Right
        });
        assert!(!looked, "at {now}");
        assert_eq!(answer, Answer::Wait(left), "at {now}");
        // a try that was not looked at is no wrong try: the wait is not
        // made longer by asking
        assert_eq!(kept, tries, "at {now}");
    }
    // a clock that went back makes the wait no shorter
    let (answer, kept) = one_try(tries, 900, || unreachable!("looked while waiting"));
    assert_eq!((answer, kept), (Answer::Wait(4), tries));

    // the wait is over: the next try is looked at, and counts
    let mut looked = false;
    let (answer, kept) = one_try(tries, 1_004, || {
        looked = true;
        Checked::Wrong
    });
    assert!(looked);
    assert_eq!(answer, Answer::Refused(Checked::Wrong));
    assert_eq!(
        kept,
        Some(WrongTries {
            wrong: 6,
            last: 1_004
        })
    );

    // the three free ones are looked at with no time between them
    let mut tries = None;
    for count in 1..=3 {
        let (answer, kept) = one_try(tries, 50, || Checked::Wrong);
        assert_eq!(answer, Answer::Refused(Checked::Wrong));
        assert_eq!(
            kept,
            Some(WrongTries {
                wrong: count,
                last: 50
            })
        );
        tries = kept;
    }
    let (answer, kept) = one_try(tries, 50, || unreachable!("looked while waiting"));
    assert_eq!((answer, kept), (Answer::Wait(1), tries));
}

#[test]
fn a_right_password_clears_the_count() {
    // from the free ones
    let two = Some(WrongTries { wrong: 2, last: 70 });
    assert_eq!(one_try(two, 70, || Checked::Right), (Answer::Right, None));
    // ... and after a wait: the next wrong try is the first again
    let many = Some(WrongTries {
        wrong: 9,
        last: 100,
    });
    assert_eq!(one_try(many, 163, || Checked::Right).0, Answer::Wait(1));
    assert_eq!(one_try(many, 164, || Checked::Right), (Answer::Right, None));
    assert_eq!(
        one_try(None, 165, || Checked::Wrong),
        (
            Answer::Refused(Checked::Wrong),
            Some(WrongTries {
                wrong: 1,
                last: 165
            })
        )
    );
    // with no count: none is made
    assert_eq!(one_try(None, 5, || Checked::Right), (Answer::Right, None));

    // WHAT COUNTS AS A WRONG TRY: one at a record, under this key or
    // another. Where no password opens the account there is nothing to
    // count, and a count that was there goes.
    assert_eq!(
        one_try(two, 80, || Checked::AnotherKey),
        (
            Answer::Refused(Checked::AnotherKey),
            Some(WrongTries { wrong: 3, last: 80 })
        )
    );
    assert_eq!(
        one_try(None, 80, || Checked::NoPassword),
        (Answer::Refused(Checked::NoPassword), None)
    );
    assert_eq!(
        one_try(two, 80, || Checked::NoPassword),
        (Answer::Refused(Checked::NoPassword), None)
    );
}
