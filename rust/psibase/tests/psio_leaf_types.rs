//! The PSIO forms of the leaf types: exact pSSZ bytes, key bytes and order,
//! I-JSON text in both directions, the schema, and rejection of what is not
//! a value. The expected bytes and texts are the ones the C++ tests pin for
//! the same types (`libraries/psibase/common/tests/leaf_types.cpp`), so the
//! two languages are checked against one set of vectors.

use async_graphql::{ScalarType, Value};
use psibase::{AccountNumber, AccountNumberPsszAccessors, Checksum256, MethodNumber};
use psio::pssz::schema_ir::{schema_for, AnyValue};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

fn method(name: &str) -> MethodNumber {
    MethodNumber::from(name)
}

/// Key order is value order, and no key is a prefix of another.
fn check_key_order<T: psio::key::KeyPack>(values: &mut Vec<(u64, T)>) {
    values.sort_by_key(|(value, _)| *value);
    for pair in values.windows(2) {
        let (a, b) = (psio::to_key(&pair[0].1), psio::to_key(&pair[1].1));
        if pair[0].0 == pair[1].0 {
            assert_eq!(a, b);
        } else {
            assert!(a < b, "{} !< {}", hex(&a), hex(&b));
            assert!(!b.starts_with(&a));
        }
    }
}

// ── AccountNumber ───────────────────────────────────────────────────────────

#[test]
fn account_number_pssz_is_the_value_little_endian() {
    assert_eq!(hex(&psio::to_pssz(&account("alice"))), "00000000008f1709");
    assert_eq!(
        hex(&psio::to_pssz(&AccountNumber::default())),
        "0000000000000000"
    );
    assert_eq!(
        hex(&psio::to_pssz(&account("alice").with_subaccount(7.into()))),
        "07000000008f1709"
    );
    assert_eq!(
        hex(&psio::to_pssz(&AccountNumber::new(0x0102030405060708))),
        "0807060504030201"
    );
    assert_eq!(psio::pssz_size(&account("alice")), 8);

    assert_eq!(
        psio::from_pssz::<AccountNumber>(&unhex("00000000008f1709")).unwrap(),
        account("alice")
    );
    assert!(psio::validate_pssz::<AccountNumber>(&unhex("00000000008f1709")).is_ok());
    for bad in ["", "00000000008f17", "00000000008f170900"] {
        assert!(psio::validate_pssz::<AccountNumber>(&unhex(bad)).is_err());
        assert!(psio::from_pssz::<AccountNumber>(&unhex(bad)).is_err());
    }

    // A view reads the member in place.
    let bytes = psio::to_pssz(&account("alice"));
    let view = psio::PsszView::<AccountNumber>::new(&bytes).unwrap();
    assert_eq!(view.value().get(), account("alice").value);
}

#[test]
fn account_number_key_is_the_value_big_endian_and_sorts_like_it() {
    assert_eq!(hex(&psio::to_key(&account("alice"))), "09178f0000000000");
    assert_eq!(
        hex(&psio::to_key(&AccountNumber::default())),
        "0000000000000000"
    );
    assert_eq!(
        hex(&psio::to_key(&AccountNumber::new(0x0102030405060708))),
        "0102030405060708"
    );
    assert_eq!(
        psio::from_key::<AccountNumber>(&unhex("09178f0000000000")).unwrap(),
        account("alice")
    );
    assert!(psio::validate_key::<AccountNumber>(&unhex("09178f00000000")).is_err());
    assert!(psio::validate_key::<AccountNumber>(&unhex("09178f000000000000")).is_err());

    let mut accounts: Vec<(u64, AccountNumber)> = [
        "",
        "a",
        "alice",
        "alicf",
        "bob",
        "a-b-c",
        "0",
        "zzzzzzzzzz",
        "z",
        "transact",
        "accounts",
        "alice2",
    ]
    .iter()
    .map(|name| account(name))
    .chain([
        account("alice").with_subaccount(1.into()),
        account("alice").with_subaccount(255.into()),
        AccountNumber::new(u64::MAX),
        AccountNumber::new(0x8000000000000000),
    ])
    .map(|a| (a.value, a))
    .collect();
    check_key_order(&mut accounts);

    // A composite key starts with the account's own key.
    assert_eq!(
        hex(&psio::to_key(&(account("alice"), 7u32))),
        "09178f000000000000000007"
    );
    assert_eq!(
        hex(&psio::key::key_prefix::<(AccountNumber, u32), _>(&(
            account("alice"),
        ))),
        "09178f0000000000"
    );
}

#[test]
fn account_number_ijson_is_the_name() {
    assert_eq!(psio::to_ijson(&account("alice")), r#""alice""#);
    assert_eq!(psio::to_ijson(&AccountNumber::default()), r#""""#);
    assert_eq!(psio::to_ijson(&account("a-b-c")), r#""a-b-c""#);
    assert_eq!(psio::to_ijson(&account("0")), r#""0""#);
    assert_eq!(psio::to_ijson(&account("zzzzzzzzzz")), r#""zzzzzzzzzz""#);
    assert_eq!(
        psio::to_ijson(&account("alice").with_subaccount(7.into())),
        r#""alice+7""#
    );
    assert_eq!(
        psio::to_ijson(&account("alice").with_subaccount(255.into())),
        r#""alice+255""#
    );
    assert_eq!(
        psio::from_ijson::<AccountNumber>(r#"  "alice"  "#).unwrap(),
        account("alice")
    );
    assert_eq!(
        psio::from_ijson::<AccountNumber>(r#""alice+7""#)
            .unwrap()
            .subaccount()
            .0,
        7
    );
    const LONG: AccountNumber = psibase::account!("abcdefghijklmnopqrstuvwx+255");
    assert_eq!(LONG.value, 0xec95_e346_6998_3bff);
    assert_eq!(
        psio::from_ijson::<AccountNumber>(r#""abcdefghijklmnopqrstuvwx+255""#).unwrap(),
        LONG
    );
    let literal = psio::to_ijson(&LONG);
    assert_eq!(literal, r##""#ozfpdizuzqoya+255""##);
    assert_eq!(psio::from_ijson::<AccountNumber>(&literal).unwrap(), LONG);
    // The same text in plain Json.
    assert_eq!(psio::to_json(&account("alice")), r#""alice""#);
}

#[test]
fn account_number_text_that_is_not_exactly_a_name_is_rejected() {
    for text in [
        r#""Alice""#,                     // upper case
        r#""-alice""#,                    // leading separator
        r#""alice-""#,                    // trailing separator
        r#""a--b""#,                      // doubled separator
        r#""abcdefghijklmnopqrstuvwxy""#, // 25 characters
        r#""al ice""#,                    // outside the alphabet
        r#""al_ice""#,
        r#""alice+0""#,   // subaccount 0 is the account itself
        r#""alice+07""#,  // not the canonical subaccount
        r#""alice+256""#, // subaccount out of range
        r#""alice+""#,
        r#""alice+x""#,
    ] {
        assert!(
            psio::from_ijson::<AccountNumber>(text).is_err(),
            "{text} was read"
        );
    }
    // Escapes are text, and this text is fine.
    assert_eq!(
        psio::from_ijson::<AccountNumber>("\"\\u0061lice\"").unwrap(),
        account("alice")
    );
    // Not a string at all.
    for text in [
        "5",
        "null",
        "true",
        r#"{"value":5}"#,
        r#"["alice"]"#,
        r#""alice" x"#,
        "",
    ] {
        assert!(
            psio::from_ijson::<AccountNumber>(text).is_err(),
            "{text} was read"
        );
    }
}

#[test]
fn account_number_text_parsers_do_not_panic() {
    // Text that names no account is the invalid account, 0; `from_exact`
    // reports it.
    for text in ["alice+", "alice+x", "alice+256", "alice+-1", "+", "++"] {
        assert_eq!(text.parse::<AccountNumber>().unwrap().value, 0, "{text}");
        assert!(AccountNumber::from_exact(text).is_err(), "{text}");
    }
}

#[test]
fn account_number_schema_is_a_custom_type_over_its_record() {
    let (schema, root) = schema_for::<AccountNumber>().unwrap();
    let AnyValue::Custom(custom) = &schema.resolve(&root).unwrap().value else {
        panic!("AccountNumber is not a Custom type in the schema");
    };
    assert_eq!(custom.id, "AccountNumber");
    let AnyValue::Object(record) = &schema.resolve(&custom.r#type).unwrap().value else {
        panic!("AccountNumber's wire type is not a record");
    };
    assert_eq!(record.members.len(), 1);
    assert_eq!(record.members[0].name, "value");
    assert!(record
        .attributes
        .iter()
        .any(|a| a.name == "definitionWillNotChange"));
    let AnyValue::Int(int) = &schema.resolve(&record.members[0].r#type).unwrap().value else {
        panic!("AccountNumber's member is not an integer");
    };
    assert_eq!((int.bits, int.isSigned), (64, false));
}

// ── MethodNumber ────────────────────────────────────────────────────────────

#[test]
fn method_number_pssz_is_the_value_little_endian() {
    const TRANSFER: MethodNumber = psibase::method!("transfer");
    assert_eq!(
        psio::to_pssz(&method("transfer")),
        TRANSFER.value.to_le_bytes()
    );
    assert_eq!(
        hex(&psio::to_pssz(&MethodNumber::default())),
        "0000000000000000"
    );
    assert_eq!(
        hex(&psio::to_pssz(&method("someVeryLongMethodNameThatHashes"))),
        "760b8601df7724aa"
    );
    assert_eq!(psio::pssz_size(&method("transfer")), 8);
    assert!(psio::validate_pssz::<MethodNumber>(&[0; 7]).is_err());
    assert!(psio::validate_pssz::<MethodNumber>(&[0; 9]).is_err());
    assert_eq!(
        psio::from_pssz::<MethodNumber>(&TRANSFER.value.to_le_bytes()).unwrap(),
        method("transfer")
    );
}

#[test]
fn method_number_key_is_the_value_big_endian_and_sorts_like_it() {
    const TRANSFER: u64 = psibase::method_raw!("transfer");
    assert_eq!(psio::to_key(&method("transfer")), TRANSFER.to_be_bytes());
    assert_eq!(
        hex(&psio::to_key(&method("someVeryLongMethodNameThatHashes"))),
        "aa2477df01860b76"
    );
    assert_eq!(
        hex(&psio::to_key(&MethodNumber::default())),
        "0000000000000000"
    );
    assert!(psio::validate_key::<MethodNumber>(&[0; 7]).is_err());

    let mut methods: Vec<(u64, MethodNumber)> = [
        "",
        "transfer",
        "setcode",
        "init",
        "credit",
        "debit",
        "a",
        "z",
        "someVeryLongMethodNameThatHashes",
        "startsession",
    ]
    .iter()
    .map(|name| method(name))
    .chain([MethodNumber::new(u64::MAX)])
    .map(|m| (m.value, m))
    .collect();
    check_key_order(&mut methods);

    // (service, method): the key of a pair is the two keys in order.
    assert_eq!(
        hex(&psio::to_key(&(account("alice"), method("transfer")))),
        format!("09178f0000000000{TRANSFER:016x}")
    );
}

#[test]
fn method_number_ijson_is_the_name() {
    assert_eq!(psio::to_ijson(&method("transfer")), r#""transfer""#);
    assert_eq!(psio::to_ijson(&MethodNumber::default()), r#""""#);
    assert_eq!(psio::to_ijson(&method("setcode")), r#""setcode""#);
    // A name that does not compress is written as its hash...
    assert_eq!(
        psio::to_ijson(&method("someVeryLongMethodNameThatHashes")),
        r##""#kujdx34aymc3w""##
    );
    // ...and read from either spelling.
    assert_eq!(
        psio::from_ijson::<MethodNumber>(r#""someVeryLongMethodNameThatHashes""#).unwrap(),
        method("someVeryLongMethodNameThatHashes")
    );
    assert_eq!(
        psio::from_ijson::<MethodNumber>(r##""#kujdx34aymc3w""##).unwrap(),
        method("someVeryLongMethodNameThatHashes")
    );
    // An identifier as written in source names the same method.
    assert_eq!(
        psio::from_ijson::<MethodNumber>(r#""setCode""#).unwrap(),
        method("setcode")
    );
    assert_eq!(
        psio::from_ijson::<MethodNumber>(r#""setCode""#).unwrap(),
        method("setCode")
    );
}

#[test]
fn method_number_text_that_names_no_method_is_rejected() {
    for text in [
        r#""bad name""#, // outside the alphabet
        r#""a-b""#,
        r#""tränsfer""#,
        r##""#abc""##,              // a hash form is '#' and 16 hex digits
        r##""#zzzzzzzzzzzzzzzz""##, // outside the hex alphabet
        r##""#7fffffffffffffff""##, // hash tag absent
        r##""#800000000000000A""##, // noncanonical uppercase digit
        r##""#nradiemmicaayrpu""##, // obsolete literal alphabet
        r##""#""##,
        r##""#abc#abc#abc#abc#""##, // 17 characters with embedded #
        "7",
        "null",
        r#"{"value":7}"#,
        r#""transfer" "x""#,
    ] {
        assert!(
            psio::from_ijson::<MethodNumber>(text).is_err(),
            "{text} was read"
        );
    }
}

#[test]
fn method_number_schema_is_a_custom_type() {
    let (schema, root) = schema_for::<MethodNumber>().unwrap();
    let AnyValue::Custom(custom) = &schema.resolve(&root).unwrap().value else {
        panic!("MethodNumber is not a Custom type in the schema");
    };
    assert_eq!(custom.id, "MethodNumber");
}

/// Test the action, event and JSON paths against the same PSIO implementation.
/// PSIO's conformance fixtures pin the numeric codes across all four languages.
#[test]
fn method_numbers_are_psios() {
    use psio::compress_name::{method_to_number, number_to_method};
    macro_rules! check_method {
        ($name:literal) => {{
            const ID: u64 = psibase::method_raw!($name);
            const METHOD: MethodNumber = psibase::method!($name);
            assert_eq!(METHOD, method($name));
            assert_eq!(ID, METHOD.value);
            assert_eq!(ID, method_to_number($name));
            let text = number_to_method(ID);
            assert_eq!(METHOD.to_string(), text);
            if METHOD.is_hashed() {
                // "#" and 13 base32 characters: the number big-endian, the
                // first character its top 4 bits. Written apart from PSIO's.
                let own: String = (0..13)
                    .map(|i| {
                        b"abcdefghijklmnopqrstuvwxyz234567"[((ID >> (60 - 5 * i)) & 31) as usize]
                            as char
                    })
                    .collect();
                assert_eq!(text, format!("#{own}"));
            } else {
                assert_eq!(text, $name.to_ascii_lowercase());
            }
            assert_eq!(text.parse::<MethodNumber>().unwrap(), METHOD);
            assert_eq!(
                psio::from_ijson::<MethodNumber>(&format!(r#""{}""#, $name)).unwrap(),
                METHOD
            );
            assert_eq!(
                psio::from_ijson::<MethodNumber>(&psio::to_ijson(&METHOD)).unwrap(),
                METHOD
            );
        }};
    }
    check_method!("getSymbolType");
    check_method!("checkFirstAuth");
    check_method!("get_resources");
    check_method!("cpu_min_unit");
    check_method!("frozenAccounts");
    check_method!("regEvIdx");
    check_method!("removeCallback");
    check_method!("rowsBySecondary");
    check_method!("create_request");
    check_method!("set_paid_occ");
    check_method!("set_code");
    check_method!("setCode");
    check_method!("a1");
    check_method!("someVeryLongMethodNameThatHashes");
    check_method!("#kujdx34aymc3w");
}

// ── The serde forms ─────────────────────────────────────────────────────────

#[test]
fn serde_reads_and_writes_psio_s_text() {
    // serde (HTTP handlers, the CLI, plugins) is PSIO's text: exactly one
    // text names an account, as in `from_ijson`.
    assert!(serde_json::from_str::<AccountNumber>(r#""Alice""#).is_err());
    assert!(serde_json::from_str::<AccountNumber>(r#"5"#).is_err());
    assert_eq!(
        serde_json::from_str::<AccountNumber>(r#""alice""#).unwrap(),
        account("alice")
    );
    assert_eq!(
        serde_json::to_string(&account("alice")).unwrap(),
        r#""alice""#
    );
    assert_eq!(
        serde_json::to_string(&account("alice")).unwrap(),
        psio::to_ijson(&account("alice"))
    );
    // A method number that compresses is written lower case; every spelling is read.
    assert_eq!(
        serde_json::to_string(&method("setCode")).unwrap(),
        r#""setcode""#
    );
    assert_eq!(
        serde_json::from_str::<MethodNumber>(r#""setCode""#).unwrap(),
        method("setCode")
    );
}

// ── Checksum256 ─────────────────────────────────────────────────────────────
//
// The value and texts of C++ `leaf_types.cpp` ("Checksum256: ...").

fn digest() -> [u8; 32] {
    std::array::from_fn(|i| 0xf0u8.wrapping_add(7 * i as u8))
}
const DIGEST_UPPER: &str = "F0F7FE050C131A21282F363D444B525960676E757C838A91989FA6ADB4BBC2C9";
const DIGEST_LOWER: &str = "f0f7fe050c131a21282f363d444b525960676e757c838a91989fa6adb4bbc2c9";

fn numbers_of(bytes: &[u8]) -> String {
    let numbers: Vec<String> = bytes.iter().map(u8::to_string).collect();
    format!("[{}]", numbers.join(","))
}

#[derive(
    Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
)]
struct WithHash {
    number: u32,
    id: Checksum256,
    maybe: Option<Checksum256>,
    list: Vec<Checksum256>,
    note: String,
}
#[derive(
    Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
)]
struct WithArray {
    number: u32,
    id: [u8; 32],
    maybe: Option<[u8; 32]>,
    list: Vec<[u8; 32]>,
    note: String,
}

#[test]
fn checksum256_pssz_and_key_are_its_32_bytes_as_the_arrays_are() {
    assert_eq!(std::mem::size_of::<Checksum256>(), 32);
    let array = digest();
    let hash = Checksum256::from(array);
    assert_eq!(hex(&psio::to_pssz(&array)), DIGEST_LOWER);
    assert_eq!(hex(&psio::to_pssz(&hash)), DIGEST_LOWER);
    assert_eq!(
        psio::from_pssz::<Checksum256>(&unhex(DIGEST_LOWER)).unwrap(),
        hash
    );
    assert_eq!(hex(&psio::to_key(&array)), DIGEST_LOWER);
    assert_eq!(hex(&psio::to_key(&hash)), DIGEST_LOWER);
    assert_eq!(
        psio::to_key(&(7u16, hash, 1u8)),
        psio::to_key(&(7u16, array, 1u8))
    );

    assert_eq!(hash, array);
    assert_eq!(<[u8; 32]>::from(hash), array);
    assert_eq!(*hash, array);
    assert_eq!(hash.len(), 32);
    assert_eq!((hash[0], hash[31]), (0xf0, 0xc9));
    assert!(Checksum256::default() < hash);
    assert_eq!(Checksum256::default(), [0u8; 32]);

    let mut other = [0u8; 32];
    other[0] = 0xab;
    other[31] = 0xcd;
    assert_eq!(
        psio::to_pssz(&WithHash {
            number: 7,
            id: hash,
            maybe: Some(other.into()),
            list: vec![hash, other.into(), Checksum256::default()],
            note: "note".into(),
        }),
        psio::to_pssz(&WithArray {
            number: 7,
            id: array,
            maybe: Some(other),
            list: vec![array, other, [0u8; 32]],
            note: "note".into(),
        })
    );
    assert_eq!(
        psio::to_pssz(&WithHash {
            number: 1,
            id: hash,
            maybe: None,
            list: vec![],
            note: String::new(),
        }),
        psio::to_pssz(&WithArray {
            number: 1,
            id: array,
            maybe: None,
            list: vec![],
            note: String::new(),
        })
    );
}

#[test]
fn checksum256_text_is_64_hex_digits_in_ijson_and_in_plain_json() {
    let array = digest();
    let hash = Checksum256::from(array);
    let text = format!(r#""{DIGEST_UPPER}""#);

    assert_eq!(psio::to_ijson(&hash), text);
    assert_eq!(psio::to_ijson(&array), text);
    assert_eq!(psio::to_json(&hash), text);
    assert_eq!(psio::to_json(&array), numbers_of(&array));
    assert_eq!(serde_json::to_string(&hash).unwrap(), text);
    assert_eq!(
        psio::to_ijson(&Checksum256::default()),
        format!(r#""{}""#, "0".repeat(64))
    );

    for read in [text.clone(), format!(r#""{DIGEST_LOWER}""#)] {
        assert_eq!(psio::from_ijson::<Checksum256>(&read).unwrap(), hash);
        assert_eq!(psio::from_json::<Checksum256>(&read).unwrap(), hash);
        assert_eq!(serde_json::from_str::<Checksum256>(&read).unwrap(), hash);
    }
    for bad in [
        format!(r#""{}""#, &DIGEST_UPPER[2..]),
        format!(r#""{DIGEST_UPPER}00""#),
        format!(r#""{}""#, &DIGEST_UPPER[1..]),
        format!(r#""G{}""#, &DIGEST_UPPER[1..]),
        format!(r#""0x{DIGEST_UPPER}""#),
        format!(r#""0x{}""#, &DIGEST_UPPER[2..]),
        r#""""#.to_string(),
        numbers_of(&array),
        "null".to_string(),
        "0".to_string(),
    ] {
        assert!(psio::from_ijson::<Checksum256>(&bad).is_err(), "{bad}");
        assert!(psio::from_json::<Checksum256>(&bad).is_err(), "{bad}");
        assert!(serde_json::from_str::<Checksum256>(&bad).is_err(), "{bad}");
    }

    let mut other = Checksum256::default();
    other[0] = 0xab;
    other[31] = 0xcd;
    let value = WithHash {
        number: 7,
        id: hash,
        maybe: Some(other),
        list: vec![hash, Checksum256::default()],
        note: "note".into(),
    };
    let expected = format!(
        r#"{{"number":7,"id":"{DIGEST_UPPER}","maybe":"AB{}CD","list":["{DIGEST_UPPER}","{}"],"note":"note"}}"#,
        "0".repeat(60),
        "0".repeat(64)
    );
    assert_eq!(psio::to_json(&value), expected);
    assert_eq!(psio::to_ijson(&value), expected);
    assert_eq!(psio::from_json::<WithHash>(&expected).unwrap(), value);
}

#[test]
fn checksum256_schema_is_a_custom_type_over_its_32_bytes() {
    let (schema, root) = schema_for::<Checksum256>().unwrap();
    let AnyValue::Custom(custom) = &schema.resolve(&root).unwrap().value else {
        panic!("Checksum256 is not a Custom type in the schema");
    };
    assert_eq!(custom.id, "Checksum256");
    let AnyValue::Custom(bytes) = &schema.resolve(&custom.r#type).unwrap().value else {
        panic!("Checksum256's wire type is not bytes");
    };
    assert_eq!(bytes.id, "hex");
    let AnyValue::Array(array) = &schema.resolve(&bytes.r#type).unwrap().value else {
        panic!("Checksum256's bytes are not an array");
    };
    assert_eq!(array.len, 32);
    let AnyValue::Int(int) = &schema.resolve(&array.r#type).unwrap().value else {
        panic!("Checksum256's array is not of integers");
    };
    assert_eq!((int.bits, int.isSigned), (8, false));
}

fn checksum256_by_schema<F: psio::json::JsonFormat>(bytes: &[u8]) -> String {
    let (schema, root) = schema_for::<Checksum256>().unwrap();
    psio::pssz::dynamic::pssz_to_json_with::<F>(&schema, &root, bytes, &psibase::schema_handlers())
        .unwrap()
        .0
}

fn checksum256_read_by_schema<F: psio::json::JsonFormat>(json: &str) -> Option<Vec<u8>> {
    let (schema, root) = schema_for::<Checksum256>().unwrap();
    psio::pssz::dynamic::json_to_pssz_with::<F>(
        &schema,
        &root,
        json.as_bytes(),
        &psibase::schema_handlers(),
    )
    .ok()
}

/// The shared vectors (`doc/consensus/vectors/checksum256-text.json`), which
/// C++ (`libraries/psibase/common/tests/checksum256_text_vectors.cpp`) and
/// the browser host (`packages/user/Supervisor/ui/src/host/pql.test.ts`)
/// read too.
#[test]
fn a_checksum256_is_the_text_the_vectors_say() {
    let path = format!(
        "{}/../../doc/consensus/vectors/checksum256-text.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let file: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    let values = file["values"].as_array().expect("values");
    let refused = file["refused"].as_array().expect("refused");
    assert!(
        values.len() >= 9 && refused.len() >= 35,
        "the file lacks cases"
    );
    let quoted = |text: &str| serde_json::to_string(text).unwrap();
    let scalar = |text: &str| <Checksum256 as ScalarType>::parse(Value::String(text.into())).ok();

    let mut read_in_another_case = 0;
    for value in values {
        let name = value["name"].as_str().unwrap();
        let bytes: Vec<u8> = value["bytes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap())
            .collect();
        let hash = Checksum256::try_from(&bytes[..]).unwrap_or_else(|_| panic!("{name}: bytes"));
        let json = quoted(value["text"].as_str().unwrap());

        assert_eq!(psio::to_ijson(&hash), json, "{name}");
        assert_eq!(psio::to_json(&hash), json, "{name}");
        assert_eq!(psio::to_ijson(&*hash), json, "{name}");
        assert_eq!(serde_json::to_string(&hash).unwrap(), json, "{name}");
        assert_eq!(checksum256_by_schema::<psio::IJson>(&bytes), json, "{name}");
        assert_eq!(checksum256_by_schema::<psio::Json>(&bytes), json, "{name}");
        assert_eq!(
            ScalarType::to_value(&hash),
            Value::String(value["text"].as_str().unwrap().into()),
            "{name}"
        );

        let reads = value["reads"].as_array().unwrap();
        read_in_another_case += reads.len();
        for read in std::iter::once(&value["text"]).chain(reads) {
            let text = read.as_str().unwrap();
            let read = quoted(text);
            assert_eq!(
                psio::from_ijson::<Checksum256>(&read).unwrap(),
                hash,
                "{name}: {read}"
            );
            assert_eq!(
                psio::from_json::<Checksum256>(&read).unwrap(),
                hash,
                "{name}: {read}"
            );
            assert_eq!(
                serde_json::from_str::<Checksum256>(&read).unwrap(),
                hash,
                "{name}: {read}"
            );
            assert_eq!(
                psio::from_ijson::<[u8; 32]>(&read).unwrap(),
                *hash,
                "{name}: {read}"
            );
            assert_eq!(
                checksum256_read_by_schema::<psio::IJson>(&read).as_deref(),
                Some(&bytes[..]),
                "{name}: {read}"
            );
            assert_eq!(
                checksum256_read_by_schema::<psio::Json>(&read).as_deref(),
                Some(&bytes[..]),
                "{name}: {read}"
            );
            assert_eq!(scalar(text), Some(hash), "{name}: {read}");
        }
    }
    assert!(
        read_in_another_case > 0,
        "the file has no text in another case"
    );

    for case in refused {
        let name = case["name"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        let json = quoted(text);
        assert!(psio::from_ijson::<Checksum256>(&json).is_err(), "{name}");
        assert!(psio::from_json::<Checksum256>(&json).is_err(), "{name}");
        assert!(
            serde_json::from_str::<Checksum256>(&json).is_err(),
            "{name}"
        );
        assert!(psio::from_ijson::<[u8; 32]>(&json).is_err(), "{name}");
        assert!(
            checksum256_read_by_schema::<psio::IJson>(&json).is_none(),
            "{name}"
        );
        assert!(
            checksum256_read_by_schema::<psio::Json>(&json).is_none(),
            "{name}"
        );
        assert!(scalar(text).is_none(), "{name}");
    }
}
