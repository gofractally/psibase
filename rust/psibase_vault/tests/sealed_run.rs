//! A sealed run's records in the terminal's vault module, through
//! `Vault::handle` alone: a record is the browser's vault's format under
//! the browser's vault's key, bound to the module's hash, the app, the
//! account and the network; and no answer of the module is, or holds, a
//! key. And the rules that need no key: how records are packed, and which
//! bytes are taken for a sealed module.

mod sealed_kit;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use psibase_vault::roots::fault as roots_fault;
use psibase_vault::sealed_run::{
    binary_fault, fault, opened_size, pack, unpack, Opened, Records, MAX_INPUT, MAX_MODULE,
    MAX_PAGES, MAX_RECORDS, RECORD_OVERHEAD,
};
use psibase_vault::{method, Reply, Request, Vault};
use sealed_kit::{sealed_module, Import, Shape};
use sha2::{Digest, Sha256};

const CHAIN: [u8; 32] = [7; 32];
const OTHER_CHAIN: [u8; 32] = [8; 32];
const BOUND_TO: &[u8] = b"psibase/vault/sealed-run/v1";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn number(name: &str) -> u64 {
    psibase_names::account_number_from_str(name)
}

/// The hash of the bytes the browser's tests call "a module's bytes".
fn module() -> [u8; 32] {
    Sha256::digest(b"a module's bytes").into()
}

/// What the sign-in hands over for `account` on `chain`, from the vault secret `[p; 32]`.
fn handed(account: &str, p: u8, chain: &[u8; 32]) -> String {
    format!(
        r#"{{"chain":"{}","account":"{}","secret":"{}"}}"#,
        hex(chain),
        number(account),
        hex(&[p; 32])
    )
}

fn request(method: &str, account: &str) -> Request {
    Request {
        method: method.to_string(),
        name: account.to_string(),
        ..Request::default()
    }
}

fn holding_on(account: &str, p: u8, chain: &[u8; 32]) -> Vault {
    let mut vault = Vault::new();
    let reply = vault.handle(&Request {
        text: handed(account, p, chain),
        ..request(method::ROOTS_HOLD, account)
    });
    assert_eq!(reply.error, None);
    vault
}

fn holding(account: &str, p: u8) -> Vault {
    holding_on(account, p, &CHAIN)
}

fn asked(app: &str, module: &[u8], records: &[&[u8]]) -> Vec<u8> {
    psio::to_pssz(&Records {
        app: app.into(),
        module: module.to_vec(),
        records: records.iter().map(|record| record.to_vec()).collect(),
    })
}

fn seal(vault: &mut Vault, account: &str, app: &str, module: &[u8], plain: &[&[u8]]) -> Reply {
    vault.handle(&Request {
        bytes: asked(app, module, plain),
        entropy: (0..plain.len())
            .flat_map(|index| [0x1b + index as u8; 12])
            .collect(),
        ..request(method::SEALED_SEAL, account)
    })
}

fn sealed(
    vault: &mut Vault,
    account: &str,
    app: &str,
    module: &[u8],
    plain: &[&[u8]],
) -> Vec<Vec<u8>> {
    let reply = seal(vault, account, app, module, plain);
    assert_eq!(reply.error, None);
    psio::from_pssz(&reply.bytes).unwrap()
}

fn open(vault: &mut Vault, account: &str, app: &str, module: &[u8], records: &[&[u8]]) -> Reply {
    vault.handle(&Request {
        bytes: asked(app, module, records),
        ..request(method::SEALED_OPEN, account)
    })
}

fn opened(vault: &mut Vault, account: &str, app: &str, module: &[u8], records: &[&[u8]]) -> Opened {
    let reply = open(vault, account, app, module, records);
    assert_eq!(reply.error, None);
    psio::from_pssz(&reply.bytes).unwrap()
}

fn not_sealed_here(index: u32) -> Opened {
    Opened {
        not_sealed_here: Some(index),
        records: vec![],
    }
}

/// records.ts `sealedRunKey`, written out a second time:
/// HMAC-SHA-256(P, u32le(1) || 15 || chain || account || app || the module's hash).
fn run_key(p: u8, chain: &[u8; 32], account: &str, app: &str, module: &[u8; 32]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&[p; 32]).unwrap();
    mac.update(&1u32.to_le_bytes());
    mac.update(&[15]);
    mac.update(chain);
    mac.update(&number(account).to_le_bytes());
    mac.update(&number(app).to_le_bytes());
    mac.update(module);
    mac.finalize().into_bytes().into()
}

/// THE RECORD IS THE BROWSER'S: `u8(1) || nonce[12] || AES-256-GCM(key,
/// nonce, plain)` bound to "psibase/vault/sealed-run/v1", under the key
/// records.ts `sealedRunKey` makes (packages/user/Vault/ui/src/sealed/records.test.ts
/// holds that file to the same formula). What the module seals is opened
/// HERE with the key and the format written out, and what is sealed here
/// the module opens.
/// FAULTS CAUGHT (each planted, seen to fail here, taken out): the kind
/// another number; the app's number, or the module's hash, left out of
/// the key; a record bound to nothing; a record with no version byte.
#[test]
fn a_record_is_the_browsers_format_under_the_browsers_key() {
    let key = run_key(0x11, &CHAIN, "alice", "notes", &module());
    let cipher = Aes256Gcm::new((&key).into());
    let mut vault = holding("alice", 0x11);
    let plain = b"amount 250";

    let record = &sealed(&mut vault, "alice", "notes", &module(), &[plain])[0];
    assert_eq!(record.len(), plain.len() + RECORD_OVERHEAD);
    assert_eq!(RECORD_OVERHEAD, 29);
    assert_eq!((record[0], &record[1..13]), (1, &[0x1b; 12][..]));
    let here = cipher
        .decrypt(
            Nonce::from_slice(&record[1..13]),
            Payload {
                msg: &record[13..],
                aad: BOUND_TO,
            },
        )
        .expect("what the module sealed opens under the key written out here");
    assert_eq!(here, plain);
    assert!(!record.windows(plain.len()).any(|w| w == plain));

    let mut made_here = vec![1];
    made_here.extend_from_slice(&[0x2c; 12]);
    made_here.extend(
        cipher
            .encrypt(
                Nonce::from_slice(&[0x2c; 12]),
                Payload {
                    msg: plain,
                    aad: BOUND_TO,
                },
            )
            .unwrap(),
    );
    assert_eq!(
        opened(&mut vault, "alice", "notes", &module(), &[&made_here]),
        Opened {
            not_sealed_here: None,
            records: vec![plain.to_vec()]
        }
    );
    // Nothing is a record too: sealed, it is 29 bytes, and opens to nothing.
    let empty = &sealed(&mut vault, "alice", "notes", &module(), &[b""])[0];
    assert_eq!(empty.len(), RECORD_OVERHEAD);
    assert_eq!(
        opened(&mut vault, "alice", "notes", &module(), &[empty]).records,
        vec![Vec::<u8>::new()]
    );
}

/// FAULTS CAUGHT (each planted, seen to fail here, taken out): the key
/// made without the module's hash, without the app, without the account's
/// number, without the network; the version byte not looked at; the
/// record's length not looked at; the first record's failure said for
/// every list (the index always 0).
#[test]
fn what_one_module_sealed_opens_for_no_other_module_app_account_or_network() {
    let mut alice = holding("alice", 0x11);
    let records = sealed(
        &mut alice,
        "alice",
        "notes",
        &module(),
        &[b"one", b"two", b"three"],
    );
    let list: Vec<&[u8]> = records.iter().map(Vec::as_slice).collect();
    assert_eq!(
        opened(&mut alice, "alice", "notes", &module(), &list).records,
        vec![b"one".to_vec(), b"two".to_vec(), b"three".to_vec()]
    );
    assert_eq!(
        opened(&mut alice, "alice", "notes", &module(), &[]),
        Opened::default()
    );

    // Another module: bytes that differ in one bit have another hash.
    let mut another = module();
    another[31] ^= 1;
    assert_eq!(
        opened(&mut alice, "alice", "notes", &another, &list),
        not_sealed_here(0)
    );
    // Another app, running the same bytes for the same account.
    assert_eq!(
        opened(&mut alice, "alice", "chat", &module(), &list),
        not_sealed_here(0)
    );
    // The app and the account each in its own place.
    let mut notes = holding("notes", 0x11);
    assert_eq!(
        opened(&mut notes, "notes", "alice", &module(), &list),
        not_sealed_here(0)
    );
    // Another account, with a secret of its own, and with the very same secret.
    for p in [0x12, 0x11] {
        let mut bob = holding("bob", p);
        assert_eq!(
            opened(&mut bob, "bob", "notes", &module(), &list),
            not_sealed_here(0),
            "bob, whose secret is {p:#x} x 32"
        );
    }
    // The same account and secret on another network.
    let mut there = holding_on("alice", 0x11, &OTHER_CHAIN);
    assert_eq!(
        opened(&mut there, "alice", "notes", &module(), &list),
        not_sealed_here(0)
    );
    // Another vault secret.
    let mut other = holding("alice", 0x12);
    assert_eq!(
        opened(&mut other, "alice", "notes", &module(), &list),
        not_sealed_here(0)
    );

    // A record that was changed, cut or added to: which of the list it was.
    let good = &records[0];
    for at in 0..records[1].len() {
        let mut changed = records[1].clone();
        changed[at] ^= 1;
        assert_eq!(
            opened(&mut alice, "alice", "notes", &module(), &[good, &changed]),
            not_sealed_here(1),
            "byte {at}"
        );
    }
    let cut = &records[2][..records[2].len() - 1];
    let longer = [&records[2][..], &[0]].concat();
    for (what, record) in [
        ("cut", cut),
        ("added to", &longer[..]),
        (
            "shorter than a record is",
            &records[2][..RECORD_OVERHEAD - 1],
        ),
        ("its version and less than a nonce", &records[2][..12]),
        ("its version alone", &records[2][..1]),
        ("nothing", &[][..]),
    ] {
        assert_eq!(
            opened(
                &mut alice,
                "alice",
                "notes",
                &module(),
                &[good, good, record]
            ),
            not_sealed_here(2),
            "{what}"
        );
    }
    // And each time it is sealed it is other bytes.
    let again = sealed(&mut alice, "alice", "notes", &module(), &[b"one", b"one"]);
    assert_ne!(again[0], again[1]);
}

/// FAULTS CAUGHT (each planted, seen to fail here, taken out): the check
/// of whose secret is held left out; the app's name not looked at; a hash
/// of another length padded; the randomness not counted.
#[test]
fn what_is_not_a_sealed_runs_records_is_refused_and_a_vault_without_the_secret_does_nothing() {
    let mut vault = holding("alice", 0x11);
    let record = &sealed(&mut vault, "alice", "notes", &module(), &[b"x"])[0];
    let bad = |reply: Reply| {
        let error = reply.error.expect("refused");
        assert!(error.starts_with(fault::BAD), "{error}");
        error
    };

    // Not held: another account, and alice once the module forgot her.
    for mut reply in [
        open(&mut vault, "bob", "notes", &module(), &[record]),
        seal(&mut vault, "bob", "notes", &module(), &[b"x"]),
    ] {
        assert!(reply
            .error
            .take()
            .unwrap()
            .starts_with(roots_fault::NOT_HELD));
    }
    // A secret held under a name that is not its account's.
    let mut misnamed = Vault::new();
    let held = misnamed.handle(&Request {
        text: handed("alice", 0x11, &CHAIN),
        ..request(method::ROOTS_HOLD, "bob")
    });
    assert_eq!(held.error, None);
    assert!(bad(open(&mut misnamed, "bob", "notes", &module(), &[record])).contains("the account"));

    for app in ["", "Not An App", "#abc"] {
        assert!(bad(open(&mut vault, "alice", app, &module(), &[record])).contains("the app"));
        assert!(bad(seal(&mut vault, "alice", app, &module(), &[b"x"])).contains("the app"));
    }
    for hash in [
        &module()[..31],
        &[module().to_vec(), vec![0]].concat()[..],
        &[],
    ] {
        assert!(bad(open(&mut vault, "alice", "notes", hash, &[record])).contains("32 bytes"));
    }
    for entropy in [vec![], vec![1; 11], vec![1; 13], vec![1; 24]] {
        let reply = vault.handle(&Request {
            bytes: asked("notes", &module(), &[b"x"]),
            entropy,
            ..request(method::SEALED_SEAL, "alice")
        });
        assert!(bad(reply).contains("12 bytes of randomness"));
    }
    let reply = vault.handle(&Request {
        bytes: b"not packed records".to_vec(),
        ..request(method::SEALED_OPEN, "alice")
    });
    bad(reply);

    vault.handle(&request(method::LOCK, ""));
    let locked = open(&mut vault, "alice", "notes", &module(), &[record]);
    assert!(locked.error.unwrap().starts_with(roots_fault::NOT_HELD));
}

/// FAULTS CAUGHT (each planted, seen to fail here, taken out): the key
/// answered beside the opened records; the key answered where a record
/// does not open.
#[test]
fn no_answer_holds_the_run_key_or_the_vault_secret() {
    let key = run_key(0x11, &CHAIN, "alice", "notes", &module());
    let mut vault = holding("alice", 0x11);
    let records = sealed(&mut vault, "alice", "notes", &module(), &[b"one", b"two"]);
    let list: Vec<&[u8]> = records.iter().map(Vec::as_slice).collect();
    let mut another = module();
    another[0] ^= 1;
    let mut changed = records[1].clone();
    *changed.last_mut().unwrap() ^= 1;
    let said = [
        seal(&mut vault, "alice", "notes", &module(), &[b"one"]),
        open(&mut vault, "alice", "notes", &module(), &list),
        open(
            &mut vault,
            "alice",
            "notes",
            &module(),
            &[list[0], &changed[..]],
        ),
        open(&mut vault, "alice", "notes", &another, &list),
        open(&mut vault, "alice", "", &module(), &list),
        open(&mut vault, "bob", "notes", &module(), &list),
    ];
    for reply in said {
        let mut all = reply.bytes.clone();
        all.extend(reply.text.bytes());
        all.extend(reply.error.unwrap_or_default().bytes());
        for (what, secret) in [("the run key", &key[..]), ("the vault secret", &[0x11; 32])] {
            let as_hex = hex(secret);
            assert!(
                !all.windows(32).any(|w| w == secret)
                    && !all.windows(64).any(|w| w == as_hex.as_bytes()),
                "an answer holds {what}"
            );
        }
    }
}

/// module.test.ts, "the packing of records beside the rest".
/// FAULTS CAUGHT (planted, seen to fail, taken out): a count over the
/// most read; a length past the end read as what is left.
#[test]
fn records_are_packed_as_a_count_each_after_its_length_then_the_rest() {
    let records = vec![vec![1, 2, 3], vec![], vec![9]];
    let packed = pack(&records, &[7, 7]);
    assert_eq!(
        packed,
        [3, 0, 0, 0, 3, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0, 1, 0, 0, 0, 9, 7, 7]
    );
    assert_eq!(unpack(&packed), Some((records, vec![7, 7])));
    assert_eq!(unpack(&pack(&[], &[])), Some((vec![], vec![])));

    assert_eq!(unpack(&[1, 0, 0]), None);
    assert_eq!(unpack(&[1, 0, 0, 0]), None);
    assert_eq!(unpack(&[1, 0, 0, 0, 2, 0, 0, 0, 5]), None);
    let most = vec![Vec::new(); MAX_RECORDS];
    assert_eq!(
        unpack(&pack(&most, &[])).map(|said| said.0.len()),
        Some(MAX_RECORDS)
    );
    let many = [
        &(MAX_RECORDS as u32 + 1).to_le_bytes()[..],
        &vec![0; 4 * (MAX_RECORDS + 1)],
    ]
    .concat();
    assert_eq!(unpack(&many), None);
}

/// op.ts `sealedRunAsked`: what a call's records and arguments come to
/// once opened and packed.
/// FAULTS CAUGHT (each planted, seen to fail here, taken out): the count,
/// or each record's length, not counted in; a record counted as long as
/// it is sealed.
#[test]
fn the_opened_input_is_counted_as_the_module_is_handed_it() {
    assert_eq!(opened_size([].into_iter(), 0), 4);
    assert_eq!(opened_size([].into_iter(), 10), 14);
    // A record of 100 bytes is 129 sealed, and 4 + 100 in the input.
    assert_eq!(opened_size([129].into_iter(), 10), 4 + 10 + 4 + 100);
    assert_eq!(
        opened_size([129, 29, 5].into_iter(), 0),
        4 + (4 + 100) + 4 + 4
    );
    assert_eq!(MAX_INPUT, 4 * 1024 * 1024);
}

fn refused(module: &[u8]) -> String {
    binary_fault(module).unwrap_or_default()
}

/// module.test.ts, "what is taken for a sealed module": what is read
/// from the bytes alone.
/// FAULTS CAUGHT (each planted, seen to fail, taken out): the start
/// section let by; a memory with no stated most taken; 257 pages taken;
/// a module with no memory of its own, or with two, taken; the size not
/// looked at; the first eight bytes not looked at; a section said to be
/// longer than the bytes taken; a number read at any length, or past 32
/// bits; a memory's limits read past the end of their section.
#[test]
fn bytes_are_taken_for_a_sealed_module_only_with_one_bounded_memory_and_no_start_function() {
    assert_eq!(binary_fault(&sealed_module(&Shape::default())), None);
    let with = |shape: Shape| sealed_module(&shape);
    let memory = |limits: &[u8]| {
        with(Shape {
            memory: Some(limits.to_vec()),
            ..Shape::default()
        })
    };
    // 256 pages at most, and 256 are taken.
    assert_eq!(MAX_PAGES, 256);
    assert_eq!(binary_fault(&memory(&[0x01, 1, 0x80, 0x02])), None);
    assert_eq!(
        refused(&memory(&[0x01, 1, 0x81, 0x02])),
        "a sealed module's memory is at most 256 pages"
    );
    let most = "a sealed module's memory states its most pages, and is neither shared nor 64-bit";
    assert_eq!(refused(&memory(&[0x00, 1])), most);
    assert_eq!(refused(&memory(&[0x03, 1, 16])), most);
    assert_eq!(refused(&memory(&[0x05, 1, 16])), most);

    assert_eq!(refused(b"not a module at all"), "not a WebAssembly module");
    assert_eq!(refused(&[]), "not a WebAssembly module");
    let whole = sealed_module(&Shape::default());
    // (Another version of the binary format, though everything after it reads as a module.)
    let mut of_version_two = whole.clone();
    of_version_two[4] = 2;
    assert_eq!(refused(&of_version_two), "not a WebAssembly module");
    for cut in [7, 9, 40, whole.len() - 1] {
        assert_eq!(
            refused(&whole[..cut]),
            "not a WebAssembly module",
            "cut at {cut}"
        );
    }
    assert_eq!(
        refused(&with(Shape {
            start: true,
            ..Shape::default()
        })),
        "a sealed module has no start function"
    );
    let own = "a sealed module has one memory of its own";
    assert_eq!(
        refused(&with(Shape {
            imports: vec![Import::Memory],
            no_memory: true,
            ..Shape::default()
        })),
        own
    );
    assert_eq!(
        refused(&with(Shape {
            no_memory: true,
            ..Shape::default()
        })),
        own
    );

    let two = [&whole[..8], &[5, 7, 2, 0x01, 1, 16, 0x01, 1, 16][..]].concat();
    assert_eq!(refused(&two), own);

    // A number of more than five bytes, or of more than 32 bits, is none; and a memory's limits end
    // within the memory section.
    assert_eq!(
        refused(&memory(&[0x01, 1, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00])),
        "not a WebAssembly module"
    );
    assert_eq!(
        refused(&memory(&[0x01, 1, 0xff, 0xff, 0xff, 0xff, 0x7f])),
        "not a WebAssembly module"
    );
    let cut_limits = [&whole[..8], &[5, 3, 1, 0x01, 1], &[0, 0]].concat();
    assert_eq!(refused(&cut_limits), "not a WebAssembly module");
    let whole_limits = [&whole[..8], &[5, 4, 1, 0x01, 1, 16], &[0, 0]].concat();
    assert_eq!(binary_fault(&whole_limits), None);

    // The most bytes, and one more: refused unread.
    let mut large = vec![0u8; MAX_MODULE + 1];
    large[..whole.len()].copy_from_slice(&whole);
    assert_eq!(refused(&large), "a sealed module is at most 8388608 bytes");
    assert_ne!(
        refused(&large[..MAX_MODULE]),
        "a sealed module is at most 8388608 bytes"
    );
}
