use super::*;

#[test]
fn constant_vectors() {
    // Independent reference encoder. These include the end symbol, final bits,
    // right padding and, when the code would need >55 bits, the SeaHash tag.
    const DIRECT: u64 = account_number_from_str("0ff1cia1"); // exactly 55 bits
    const HASHED: u64 = account_number_from_str("0ff1ciai"); // 56 bits
    const MAX_SUB: u64 = account_number_from_str("abcdefghijklmnopqrstuvwx+255");
    assert_eq!(DIRECT, 0x7402_337a_0617_8e00);
    assert_eq!(HASHED, 0xb196_094b_d0f1_eb00);
    assert_eq!(MAX_SUB, 0x866c_01c5_bde3_a7ff);
    for (s, expected) in [
        ("", 0),
        ("a", 0x0300_0000_0000_0000),
        ("alice", 0x0917_8f00_0000_0000),
        ("alice+7", 0x0917_8f00_0000_0007),
        ("tokens", 0x1fa6_6af4_0000_0000),
        ("exchange", 0x02be_d3d2_1000_0000),
        ("auth-rcovr", 0x0b3c_8403_31ff_7600),
        ("0ff1cia1", DIRECT),
        ("#b196094bd0f1eb00", HASHED),
        ("#866c01c5bde3a700+255", MAX_SUB),
        ("#8000000000000000", 1 << 63),
        ("#ffffffffffffff00+255", u64::MAX),
    ] {
        assert_eq!(account_number_from_str(s), expected, "{s}");
        assert_eq!(account_number_to_string(expected), s);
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
        "#0000000000000000",
        "#ffffffffffffffff",
        "#f0000000000000000",
        "#FFFFFFFFFFFFFF00",
        "#8000000000000001",
        "#ffffffffffffff00+0",
        "#ffffffffffffff00+01",
        "#ffffffffffffff00+256",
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
        (1, "#0000000000000000+1"),
        (255, "#0000000000000000+255"),
        (256, "#0000000000000100"),
        (0x0917_8f00_0000_0100, "#09178f0000000100"),
        (0x0917_8f00_0000_0107, "#09178f0000000100+7"),
        ((1 << 63) - 1, "#7fffffffffffff00+255"),
    ] {
        assert_eq!(account_number_to_string(n), text);
        assert_eq!(account_number_from_str(text), n, "{text}");
    }
    const MALFORMED: u64 = account_number_from_str("#09178f0000000100+7");
    assert_eq!(MALFORMED, 0x0917_8f00_0000_0107);
    for s in [
        "#09178f0000000000",
        "#09178f0000000000+7",
        "#0300000000000000",
    ] {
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
        let text = account_number_to_string(id);
        assert_eq!(account_number_from_str(&text), id);
        if id >> 63 == 0 {
            assert_eq!(text, name);
        } else {
            let hash = seahash::hash(name.as_bytes());
            assert_eq!(id, (hash << 8) | (1 << 63));
        }

        let raw = next();
        let decoded = account_number_to_string(raw);
        assert_eq!(decoded.is_empty(), raw == 0);
        assert_eq!(account_number_from_str(&decoded), raw);
    }
}
