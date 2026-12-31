use super::*;

#[test]
fn constant_vectors() {
    // Independent reference encoder. These include the end symbol, final bits,
    // right padding and, when the code would need >55 bits, the XXH64 tag.
    const DIRECT: u64 = account_number_from_str("0ff1cia1"); // exactly 55 bits
    const HASHED: u64 = account_number_from_str("0ff1ciai"); // 56 bits
    const MAX_SUB: u64 = account_number_from_str("abcdefghijklmnopqrstuvwx+255");
    assert_eq!(DIRECT, 0x7402_337a_0617_8e00);
    assert_eq!(HASHED, 0xfd27_333a_b124_ec00);
    assert_eq!(MAX_SUB, 0xec95_e346_6998_3bff);
    for (s, expected) in [
        ("", 0),
        ("a", 0x0300_0000_0000_0000),
        ("alice", 0x0917_8f00_0000_0000),
        ("alice+7", 0x0917_8f00_0000_0007),
        ("tokens", 0x1fa6_6af4_0000_0000),
        ("exchange", 0x02be_d3d2_1000_0000),
        ("auth-rcovr", 0x0b3c_8403_31ff_7600),
        ("0ff1cia1", DIRECT),
        ("#p2jzthkysj3aa", HASHED),
        ("#ozfpdizuzqoya+255", MAX_SUB),
        ("#iaaaaaaaaaaaa", 1 << 63),
        ("#p7777777777ya+255", u64::MAX),
    ] {
        assert_eq!(account_number_from_str(s), expected, "{s}");
        assert_eq!(account_number_to_string(expected), s);
    }
}

// XXH64, seed 0, against values from the reference implementation (the
// xxHash project's published checks and the xxhash-rust crate). The last is
// longer than 32 bytes: the four-lane part, which no account name reaches.
#[test]
fn the_hash_is_xxh64() {
    for (text, hash) in [
        ("", 0xef46_db37_51d8_e999u64),
        ("a", 0xd24e_c4f1_a98c_6e5b),
        ("abc", 0x44bc_2cf5_ad77_0999),
        (
            "Nobody inspects the spammish repetition",
            0xfbce_a83c_8a37_8bf1,
        ),
    ] {
        assert_eq!(account_hash(text.as_bytes()), hash, "{text}");
    }
}

#[test]
fn numbers_must_be_canonical() {
    for s in [
        "A",
        "Z9",
        "A-bc",
        "a--b",
        "a-",
        "-a",
        "0x_",
        "a\n",
        "あ",
        "😄",
        "a\0b",
        "abcdefghijklmnopqrstuvwxy",
        "-",
        "+1",
        "a+0",
        "a+01",
        "a+256",
        "a+-2",
        "a++1",
        "a+1+1",
        "a+999999999999999999999999",
        "a+\u{0661}",
        "#",
        "#8",
        "#aaaaaaaaaaaaa",
        "#p777777777777",
        "#iaaaaaaaaaaaaa",
        "#P7777777777YA",
        "#fd27333ab124ec00",
        "#q7777777777ya",
        "#iaaaaaaaaaa1a",
        "#iaaaaaaaaaaa",
        "#iaaaaaaaaaaab",
        "#p7777777777ya+0",
        "#p7777777777ya+01",
        "#p7777777777ya+256",
    ] {
        assert!(!is_account_name(s), "{s}");
        assert_eq!(account_number_from_str(s), 0, "{s}");
        assert_eq!(pack_account_name(s), 0, "{s}");
    }
}

// An arithmetic payload that is no spelling's code has the hex form, so an
// ID read off the wire is never shown as nothing and always parses back.
// The hex form of an ID that has a spelling is refused: one text per ID.
#[test]
fn malformed_numbers_have_text() {
    for (n, text) in [
        (1, "#aaaaaaaaaaaaa+1"),
        (255, "#aaaaaaaaaaaaa+255"),
        (256, "#aaaaaaaaaaaia"),
        (0x0917_8f00_0000_0100, "#asf4paaaaaaia"),
        (0x0917_8f00_0000_0107, "#asf4paaaaaaia+7"),
        ((1 << 63) - 1, "#h7777777777ya+255"),
    ] {
        assert_eq!(account_number_to_string(n), text);
        assert_eq!(account_number_from_str(text), n, "{text}");
    }
    const MALFORMED: u64 = account_number_from_str("#asf4paaaaaaia+7");
    assert_eq!(MALFORMED, 0x0917_8f00_0000_0107);
    for s in ["#asf4paaaaaaaa", "#asf4paaaaaaaa+7", "#agaaaaaaaaaaa"] {
        assert_eq!(account_number_from_str(s), 0, "{s}");
    }
}

#[test]
fn base38_spelling_is_lossless() {
    const ALICE: u128 = pack_account_name("alice");
    assert_eq!(ALICE, 0x1488_8dbc_45b3_1620_8f91_8278_9da0_0000);
    let mut last = 0;
    for name in [
        "0",
        "0a",
        "a",
        "a-0",
        "a0",
        "abc",
        "abcdefghijklmnopqrstuvwx",
        "ali",
        "alice",
        "alice-7",
        "alice0",
        "bitcoin",
        "z",
        "zzzzzzzzzzzzzzzzzzzzzzzz",
    ] {
        let p = pack_account_name(name);
        assert!(p > last);
        assert_eq!(unpack_account_name(p), name);
        last = p;
    }
    assert_eq!(last, 38u128.pow(24) - 1);
    for invalid in [0, 1, ALICE + 1, last + 1, u128::MAX] {
        assert!(unpack_account_name(invalid).is_empty());
    }
}

#[test]
fn generated_names_and_arbitrary_wire_values() {
    let mut state = 0xa703_5a36_5c91_11d6u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for i in 0..10_000 {
        let mut name = String::new();
        let len = i % 24 + 1;
        for pos in 0..len {
            let symbols = if pos > 0 && pos + 1 < len && !name.ends_with('-') {
                37
            } else {
                36
            };
            name.push(
                b"0123456789abcdefghijklmnopqrstuvwxyz-"[(next() % symbols) as usize] as char,
            );
        }
        assert_eq!(unpack_account_name(pack_account_name(&name)), name);
        let id = account_number_from_str(&name);
        assert_ne!(id, 0);
        // A name's spelling is no number whose primary is 0 (0 to 255):
        // 1 to 255 have a text all the same, and it is no name's
        // (`malformed_numbers_have_text`).
        assert_ne!(id & !0xff, 0, "{name}");
        let text = account_number_to_string(id);
        assert_eq!(account_number_from_str(&text), id);
        if id >> 63 == 0 {
            assert_eq!(text, name);
        } else {
            let hash = account_hash(name.as_bytes());
            assert_eq!(id, (hash << 8) | (1 << 63));
        }

        let raw = next();
        let decoded = account_number_to_string(raw);
        assert_eq!(decoded.is_empty(), raw == 0);
        assert_eq!(account_number_from_str(&decoded), raw);
    }
}

// The shared rows every reader of account names checks: this crate, the C++
// coder (libraries/psibase/common/tests/name.cpp), the browser's coder
// (packages/shared-ui/lib/account-codec.ts) and the Python tools. The file is
// doc/consensus/vectors/account-names.json. This test writes it when
// PSIBASE_WRITE_ACCOUNT_NAME_VECTORS=1 and otherwise fails when the file is
// not, byte for byte, what this coder gives.
//
// THE FAULT it keeps out: one language's coder differing from another's for
// some class of name (a hashed name, a sub-account, a number with no
// spelling), which would be two different accounts under one name.
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn shared_vectors() -> String {
    let mut state = 0x243f_6a88_85a3_08d3u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    // Spellings: the fixed ones first (the limits of each class), then
    // generated ones of every length.
    let mut names: Vec<String> = [
        "a",
        "z",
        "0",
        "9",
        "a0",
        "0a",
        "a-0",
        "alice",
        "bob",
        "tokens",
        "exchange",
        "auth-rcovr",
        "0ff1cia1",
        "0ff1ciai",
        "abcdefghijklmnopqrstuvwx",
        "zzzzzzzzzzzzzzzzzzzzzzzz",
        "000000000000000000000000",
        "a-b-c-d-e-f-g-h-i-j-k-l",
        "eeeeeeeeeeeeeeeeeeeeeeee",
        "prod",
        "psibase",
        "accounts",
        "transact",
        "verify-sig",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for i in 0..360 {
        let mut name = String::new();
        let len = i % 24 + 1;
        for pos in 0..len {
            let symbols = if pos > 0 && pos + 1 < len && !name.ends_with('-') {
                37
            } else {
                36
            };
            name.push(
                b"0123456789abcdefghijklmnopqrstuvwxyz-"[(next() % symbols) as usize] as char,
            );
        }
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let mut out = String::from("{\n \"version\": 1,\n");
    out.push_str(" \"_\": \"Account names and their numbers. Written by rust/psibase_names (PSIBASE_WRITE_ACCOUNT_NAME_VECTORS=1 cargo test -p psibase_names). names: reading `name` gives `number`; writing `number` gives `text` (the name, or # and 13 base32 characters when the name is hashed: the spelling of a hashed name is not in its number); reading `text` gives `number`. A row with `sub` is the same for name+sub. numbers: writing `number` gives `text` and reading `text` gives `number`, for numbers that are no name's code as well. refused: reading gives 0 (no account). Numbers are decimal strings.\",\n");
    out.push_str(" \"names\": [\n");
    let mut rows = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let subs: &[u64] = match i % 8 {
            0 => &[0, 1, 255],
            3 => &[0, 7],
            _ => &[0],
        };
        for &sub in subs {
            let spelled = if sub == 0 {
                name.clone()
            } else {
                format!("{name}+{sub}")
            };
            assert!(is_account_name(name), "{name}");
            let id = account_number_from_str(&spelled);
            assert_ne!(id, 0, "{spelled}");
            assert_eq!(id & 0xff, sub);
            let text = account_number_to_string(id);
            assert_eq!(account_number_from_str(&text), id);
            let hashed = id >> 63 == 1;
            assert_eq!(hashed, text != spelled);
            rows.push(format!(
                "  {{\"name\": {}, \"number\": \"{}\", \"hex\": \"{:016x}\", \"hashed\": {}, \"text\": {}}}",
                json_string(&spelled),
                id,
                id,
                hashed,
                json_string(&text)
            ));
        }
    }
    out.push_str(&rows.join(",\n"));
    out.push_str("\n ],\n \"numbers\": [\n");
    let mut numbers: Vec<u64> = vec![
        1,
        255,
        256,
        0x0917_8f00_0000_0000,
        0x0917_8f00_0000_0007,
        0x0917_8f00_0000_0100,
        0x0917_8f00_0000_0107,
        (1 << 63) - 1,
        1 << 63,
        (1 << 63) | 0xff,
        u64::MAX,
        u64::MAX - 0xff,
    ];
    for _ in 0..120 {
        numbers.push(next());
    }
    for _ in 0..40 {
        // Arithmetic side with an empty sub-account byte: mostly no name's code.
        numbers.push((next() >> 1) & !0xff);
    }
    let mut rows = Vec::new();
    for n in numbers {
        let text = account_number_to_string(n);
        assert!(!text.is_empty());
        assert_eq!(account_number_from_str(&text), n, "{text}");
        rows.push(format!(
            "  {{\"number\": \"{}\", \"hex\": \"{:016x}\", \"text\": {}}}",
            n,
            n,
            json_string(&text)
        ));
    }
    out.push_str(&rows.join(",\n"));
    out.push_str("\n ],\n \"refused\": [\n");
    let refused = [
        "A",
        "Z9",
        "A-bc",
        "a--b",
        "a-",
        "-a",
        "0x_",
        "a\n",
        "あ",
        "😄",
        "a\0b",
        "a b",
        " a",
        "a ",
        "abcdefghijklmnopqrstuvwxy",
        "-",
        "+1",
        "a+0",
        "a+01",
        "a+256",
        "a+-2",
        "a++1",
        "a+1+1",
        "a+999999999999999999999999",
        "a+\u{0661}",
        "a+",
        "#",
        "#8",
        "#aaaaaaaaaaaaa",
        "#p777777777777",
        "#iaaaaaaaaaaaaa",
        "#P7777777777YA",
        "#fd27333ab124ec00",
        "#q7777777777ya",
        "#iaaaaaaaaaa1a",
        "#iaaaaaaaaaaa",
        "#iaaaaaaaaaaab",
        "#p7777777777ya+0",
        "#p7777777777ya+01",
        "#p7777777777ya+256",
        "#asf4paaaaaaaa",
        "#asf4paaaaaaaa+7",
        "#agaaaaaaaaaaa",
        "a.b",
        "a_b",
        "alice/1",
    ];
    let mut rows = Vec::new();
    for s in refused {
        assert!(!is_account_name(s), "{s}");
        assert_eq!(account_number_from_str(s), 0, "{s}");
        rows.push(format!("  {}", json_string(s)));
    }
    out.push_str(&rows.join(",\n"));
    out.push_str("\n ]\n}\n");
    out
}

/// THE FAULT THESE CATCH: a constant made from text that is no name (the
/// number 0), which a host or the chain then refuses only when it is sent.
/// In a `const` the same check stops the build; here it is seen stopping.
#[test]
fn a_constant_of_a_name_is_its_number() {
    const SET_CODE: MethodNumber = MethodNumber::constant("setCode");
    const BRIDGE: AccountNumber = AccountNumber::constant("bridge");
    assert_eq!(SET_CODE, MethodNumber::from_name("setCode"));
    assert_eq!(BRIDGE, AccountNumber::from_name("bridge"));
    assert_eq!(crate::method!("setCode"), SET_CODE);
    assert_eq!(crate::account!("bridge"), BRIDGE);
    assert_ne!(SET_CODE.value, 0);
    assert_ne!(BRIDGE.value, 0);
}

#[test]
#[should_panic(expected = "this text is no method's name")]
fn a_constant_of_text_that_is_no_methods_name_stops() {
    let text = String::from("set code");
    MethodNumber::constant(&text);
}

#[test]
#[should_panic(expected = "this text is no account's name")]
fn a_constant_of_text_that_is_no_accounts_name_stops() {
    let text = String::from("ends-in-a-dash-");
    AccountNumber::constant(&text);
}

#[test]
fn the_shared_vector_file_is_what_this_coder_gives() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../doc/consensus/vectors/account-names.json"
    );
    let made = shared_vectors();
    if std::env::var_os("PSIBASE_WRITE_ACCOUNT_NAME_VECTORS").is_some() {
        std::fs::write(path, &made).unwrap();
        return;
    }
    let stored = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        stored == made,
        "{path} is not what this coder gives; run with PSIBASE_WRITE_ACCOUNT_NAME_VECTORS=1 if the change is meant"
    );
}
