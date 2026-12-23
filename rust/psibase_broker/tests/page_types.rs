//! A page's types, written from a plugin's interface (`reflect::typescript`)
//! and held current by the plugin's own tests (`page_types!`).
//!
//! A type in that text is a claim about the broker: what its reader takes
//! for a method's arguments and what its writer gives for a result (a named
//! type serves both). The claims that are not plain are shown here through
//! that reader and that writer, beside the text itself
//! (`tests/page-types/till.gen.ts`).

use psibase_broker::reflect::{hold_page_types, hold_page_types_as, Reflect, WRITE_FIXTURES};
use psibase_client_plugin::interface;
use psio::pssz::BoundedList;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sum {
    pub unit: u16,
    pub amount: u64,
    pub back: i64,
    pub fee_ppm: u32,
    pub reference: [u8; 4],
    pub route: Vec<u8>,
    pub note: Option<String>,
    pub exact: bool,
}

/// Bytes of any count, of a fixed count, and bound.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    pub image: Vec<u8>,
    pub id: [u8; 20],
    pub name: BoundedList<u8, 64>,
}

interface! {
    pub trait Api = "till" {
        fn pay(to: String, unit: u16, amount: u64, secret: Option<[u8; 4]>) -> Sum;
        fn sums(amounts: Vec<u64>) -> Vec<Sum>;
        fn keep(image: Vec<u8>, id: [u8; 20], name: BoundedList<u8, 64>) -> Kept;
        fn tag(tag: BoundedList<u8, 8>) -> BoundedList<u8, 8>;
        fn all() -> u128;
        fn none();
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "till.events" {
            fn paid(amount: u64, route: Vec<u8>);
        }
    }
}

/// The packed schema, as a plugin crate's `__schema()` gives it.
fn schema() -> Vec<u8> {
    let mut builder = psio::pssz::schema_ir::SchemaBuilder::new();
    builder.insert_interface::<api::Tag>().unwrap();
    builder.insert_argument_lists::<api::Tag>().unwrap();
    builder.insert_interface::<events::api::Tag>().unwrap();
    builder.insert_argument_lists::<events::api::Tag>().unwrap();
    psio::to_pssz(&builder.finish())
}

fn till() -> Reflect {
    Reflect::new("till", &schema()).unwrap()
}

// The text itself, and the one line a plugin's tests hold it with.
psibase_broker::page_types!("till", schema, "tests/page-types/till.gen.ts");

/// The same line where there is no such file, and no folder to write one
/// in: the test it makes fails, whether asked to write or not.
mod nowhere {
    psibase_broker::page_types!(
        #[should_panic(expected = "tests/page-types/nowhere/till.gen.ts")]
        "till",
        super::schema,
        "tests/page-types/nowhere/till.gen.ts"
    );
}

/// The largest whole number a page's `number` holds exactly.
const SAFE: u64 = (1 << 53) - 1;

fn pay(amount: &str) -> anyhow::Result<Vec<u8>> {
    till().request_body(
        "pay",
        &format!("{{\"to\":\"bob\",\"unit\":840,\"amount\":{amount},\"secret\":null}}"),
    )
}

fn paid(amount: u64) -> Vec<u8> {
    psio::to_pssz(&("bob".to_string(), 840u16, amount, None::<[u8; 4]>))
}

#[test]
fn a_64_bit_integer_is_read_bare_while_a_page_holds_it_exactly_or_as_its_digits() {
    // number: bare, up to 2^53 - 1.
    assert_eq!(pay("200").unwrap(), paid(200));
    assert_eq!(pay(&SAFE.to_string()).unwrap(), paid(SAFE));
    // `${bigint}`: the text of its digits, whatever its size.
    assert_eq!(pay("\"200\"").unwrap(), paid(200));
    assert_eq!(pay(&format!("\"{}\"", u64::MAX)).unwrap(), paid(u64::MAX));
    // A bare number past what a page's number holds is not taken: the page
    // that wrote it has already lost digits.
    assert!(pay(&(SAFE + 1).to_string()).is_err());
    // Text that is not a whole number is not an amount.
    for not_whole in [
        "\"200.0000\"",
        "\"200.\"",
        "\"2e2\"",
        "\"\"",
        "\"PSI\"",
        "200.5",
    ] {
        let why = format!("{:#}", pay(not_whole).expect_err(not_whole));
        assert!(why.contains("the arguments of pay"), "{not_whole}: {why}");
    }
}

#[test]
fn a_64_bit_integer_is_written_bare_while_a_page_holds_it_exactly_and_as_its_digits_beyond() {
    let written = |amount: u64, back: i64| {
        let sum = Sum {
            unit: 840,
            amount,
            back,
            fee_ppm: u32::MAX,
            ..Default::default()
        };
        till().result_json("pay", &psio::to_pssz(&sum)).unwrap()
    };
    let text = written(SAFE, -(SAFE as i64));
    assert!(text.contains(&format!("\"amount\":{SAFE},")), "{text}");
    assert!(text.contains(&format!("\"back\":-{SAFE},")), "{text}");
    let text = written(SAFE + 1, -(SAFE as i64) - 1);
    assert!(
        text.contains(&format!("\"amount\":\"{}\",", SAFE + 1)),
        "{text}"
    );
    assert!(
        text.contains(&format!("\"back\":\"-{}\",", SAFE + 1)),
        "{text}"
    );
    // Narrower integers are numbers, always.
    assert!(text.contains("\"unit\":840,"), "{text}");
    assert!(
        text.contains(&format!("\"fee_ppm\":{},", u32::MAX)),
        "{text}"
    );
    // A list of them, each by the same rule; an event's too.
    let list = till()
        .request_body("sums", &format!("{{\"amounts\":[1,\"{}\"]}}", u64::MAX))
        .unwrap();
    assert_eq!(list, psio::to_pssz(&(vec![1u64, u64::MAX],)));
    assert_eq!(
        till().event_args_json("paid", &psio::to_pssz(&(SAFE + 1, vec![0xabu8]))),
        format!("{{\"amount\":\"{}\",\"route\":\"AB\"}}", SAFE + 1)
    );
}

#[test]
fn a_wider_integer_is_its_digits_when_written_and_read_as_them_or_bare() {
    let all = |n: u128| till().result_json("all", &psio::to_pssz(&n)).unwrap();
    assert_eq!(all(7), "\"7\"");
    assert_eq!(all(u128::MAX), format!("\"{}\"", u128::MAX));
    let read = |json: &str| till().result_body("all", json);
    assert_eq!(read("7").unwrap(), psio::to_pssz(&7u128));
    assert_eq!(
        read(&format!("\"{}\"", u128::MAX)).unwrap(),
        psio::to_pssz(&u128::MAX)
    );
    assert!(read("\"7.0\"").is_err());
}

const MARK: &str = "00112233445566778899AABBCCDDEEFF";

#[test]
fn bytes_are_hex_in_the_json_or_handed_beside_it() {
    // `Uint8Array | string`: of any count, of a fixed count, bound.
    let kept = Kept {
        image: vec![9, 0xab],
        id: [7; 20],
        name: BoundedList(vec![1, 2, 3]),
    };
    let packed = psio::to_pssz(&(kept.image.clone(), kept.id, kept.name.clone()));
    // string: hex in the JSON, of either case.
    for (image, id) in [("09AB", "07".repeat(20)), ("09ab", "07".repeat(20))] {
        let json = format!("{{\"image\":\"{image}\",\"id\":\"{id}\",\"name\":\"010203\"}}");
        assert_eq!(till().request_body("keep", &json).unwrap(), packed);
    }
    // Uint8Array: beside the JSON, each at its marker.
    let json = format!(
        "{{\"image\":\"{MARK}00000000\",\"id\":\"{MARK}00000001\",\"name\":\"{MARK}00000002\"}}"
    );
    let beside = vec![kept.image.clone(), kept.id.to_vec(), kept.name.0.clone()];
    assert_eq!(
        till()
            .request_body_beside("keep", &json, MARK, beside.clone())
            .unwrap(),
        packed
    );
    // A result: hex to a call that gave none, the bytes beside to one that did.
    let result = psio::to_pssz(&kept);
    assert_eq!(
        till().result_json("keep", &result).unwrap(),
        format!(
            "{{\"image\":\"09AB\",\"id\":\"{}\",\"name\":\"010203\"}}",
            "07".repeat(20)
        )
    );
    let given = till().result_json_beside("keep", &result).unwrap();
    assert_eq!(given.bytes, beside);
    assert!(!given.json.contains("09AB"), "{}", given.json);
}

#[test]
fn bytes_of_a_count_or_bound_that_is_not_a_markers_are_hex_or_handed_beside_alike() {
    // (A marker is 20 bytes; these places hold exactly 4, and at most 8.)
    let secret = [1u8, 2, 3, 0xff];
    let pay =
        |secret: &str| format!("{{\"to\":\"bob\",\"unit\":840,\"amount\":5,\"secret\":{secret}}}");
    let marked = format!("\"{MARK}00000000\"");
    let packed = psio::to_pssz(&("bob".to_string(), 840u16, 5u64, Some(secret)));
    assert_eq!(
        till().request_body("pay", &pay("\"010203ff\"")).unwrap(),
        packed
    );
    assert_eq!(
        till()
            .request_body_beside("pay", &pay(&marked), MARK, vec![secret.to_vec()])
            .unwrap(),
        packed
    );
    let packed = psio::to_pssz(&(BoundedList::<u8, 8>(vec![10, 11]),));
    assert_eq!(
        till().request_body("tag", "{\"tag\":\"0A0B\"}").unwrap(),
        packed
    );
    assert_eq!(
        till()
            .request_body_beside(
                "tag",
                &format!("{{\"tag\":{marked}}}"),
                MARK,
                vec![vec![10, 11]]
            )
            .unwrap(),
        packed
    );
    // A result that holds them: hex to a call that gave none, the bytes beside to one that did.
    let sum = Sum {
        reference: secret,
        route: vec![9, 0xab],
        ..Default::default()
    };
    let result = psio::to_pssz(&sum);
    let text = till().result_json("pay", &result).unwrap();
    assert!(
        text.contains("\"reference\":\"010203FF\",\"route\":\"09AB\""),
        "{text}"
    );
    let given = till().result_json_beside("pay", &result).unwrap();
    assert_eq!(given.bytes, vec![secret.to_vec(), vec![9, 0xab]]);
    assert!(!given.json.contains("010203FF"), "{}", given.json);
    let result = psio::to_pssz(&BoundedList::<u8, 8>(vec![10, 11]));
    assert_eq!(till().result_json("tag", &result).unwrap(), "\"0A0B\"");
    let given = till().result_json_beside("tag", &result).unwrap();
    assert_eq!(given.bytes, vec![vec![10u8, 11]]);
    assert!(!given.json.contains("0A0B"), "{}", given.json);
}

/// A file of one test's own, in the machine's place for such files. It is
/// removed when the test ends, however it ends: a failed assertion leaves
/// nothing behind there.
struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    Scratch(std::env::temp_dir().join(format!("page-types-{}-{name}.gen.ts", std::process::id())))
}

/// The same interface after one method's argument was renamed.
fn changed() -> Vec<u8> {
    let mut schema: psio::pssz::schema_ir::Schema = psio::from_pssz(&schema()).unwrap();
    for interface in &mut schema.interfaces {
        for func in &mut interface.funcs {
            for param in &mut func.params {
                if param.name == "unit" {
                    param.name = "symbol".to_string();
                }
            }
        }
    }
    psio::to_pssz(&schema)
}

#[test]
fn a_file_that_is_missing_or_not_the_interface_fails_and_is_left_as_it_is() {
    let scratch = scratch("held");
    let file = &scratch.0;
    let _ = std::fs::remove_file(file);
    // Missing: it says the file and how it is written; nothing is made.
    let why = format!(
        "{:#}",
        hold_page_types_as("till", &schema(), file, false).unwrap_err()
    );
    assert!(why.contains(&file.display().to_string()), "{why}");
    assert!(why.contains("PSIO_WRITE_FIXTURES=1"), "{why}");
    assert!(!file.exists());
    // Written when told to, and then it holds.
    hold_page_types_as("till", &schema(), file, true).unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(
        text.contains("pay: { args: { to: string; unit: number;"),
        "{text}"
    );
    hold_page_types_as("till", &schema(), file, false).unwrap();
    // The interface changed: the file no longer holds, says so, and is not touched.
    let why = format!(
        "{:#}",
        hold_page_types_as("till", &changed(), file, false).unwrap_err()
    );
    assert!(why.contains("is not the interface `till` has now"), "{why}");
    assert!(why.contains("PSIO_WRITE_FIXTURES=1"), "{why}");
    assert_eq!(std::fs::read_to_string(file).unwrap(), text);
    // Told to write, it is the changed interface's.
    hold_page_types_as("till", &changed(), file, true).unwrap();
    let after = std::fs::read_to_string(file).unwrap();
    assert!(
        after.contains("pay: { args: { to: string; symbol: number;"),
        "{after}"
    );
    std::fs::remove_file(file).unwrap();
    // What is not a schema is said, and writes nothing.
    let why = format!(
        "{:#}",
        hold_page_types_as("till", &[1, 2, 3], file, true).unwrap_err()
    );
    assert!(why.contains("not a schema"), "{why}");
    assert!(!file.exists());
}

#[test]
fn only_the_named_variable_has_a_file_written() {
    let scratch = scratch("ordinary");
    let file = &scratch.0;
    std::fs::write(file, "// of an interface the plugin had before\n").unwrap();
    let held = hold_page_types("till", &schema(), file);
    let now = std::fs::read_to_string(file).unwrap();
    if std::env::var_os(WRITE_FIXTURES).is_none() {
        // The ordinary run: it fails and the file is as it was.
        assert!(held.is_err());
        assert_eq!(now, "// of an interface the plugin had before\n");
    } else {
        // A run that was asked to write: it is the interface's now.
        held.unwrap();
        assert!(now.contains("export type TillMethods = {"), "{now}");
    }
}

/// What the two tests above lean on to leave the machine's place for such
/// files as they found it.
#[test]
fn a_tests_own_file_is_gone_when_the_test_ends_well_or_in_a_failed_assertion() {
    let ended_well = {
        let scratch = scratch("ended-well");
        std::fs::write(&scratch.0, "of a test that ends well\n").unwrap();
        scratch.0.clone()
    };
    assert!(!ended_well.exists());

    // The name only: nothing is there yet for this one to remove.
    let failed = scratch("failed").0.clone();
    std::panic::catch_unwind(|| {
        let scratch = scratch("failed");
        std::fs::write(&scratch.0, "of a test that fails\n").unwrap();
        assert!(
            !scratch.0.exists(),
            "failed on purpose, as a test's own assertion would"
        );
    })
    .unwrap_err();
    assert!(!failed.exists());
}
