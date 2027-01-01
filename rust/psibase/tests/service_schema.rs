//! The `ServiceSchema` record against the sample of the interop
//! specification (`doc/migrations/2026-11-fracpack-to-pssz/flip-interop.md` section 2
//! of the C++ flip branch):
//! a service with `credit(to, amount, memo)`, `getRow(AccountNumber)` with an
//! unnamed parameter, `init()` and one table, as C++ `psio::to_ijson` writes
//! its schema. `tests/service-schema-sample.json` is that text.

#![allow(non_snake_case)]

use psibase::{AccountNumber, ServiceSchema, ToServiceSchema};
use psio::pssz::dynamic::{self, Compare};

const SAMPLE: &str = include_str!("service-schema-sample.json");

#[psibase::service_tables]
mod tables {
    use psibase::AccountNumber;

    #[table(name = "RowTable", index = 0)]
    #[derive(
        Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
    )]
    pub struct Row {
        #[primary_key]
        pub owner: AccountNumber,
        pub n: u64,
    }
}

/// The sample's declaration in Rust. (`getRow`'s parameter has a name
/// here: a Rust action always names its parameters.)
#[psibase::service(name = "svc", dispatch = false, tables = "tables")]
#[allow(unused_variables)]
mod service {
    use crate::tables::Row;
    use psibase::AccountNumber;
    use psio::pssz::RawString;

    #[action]
    fn credit(to: AccountNumber, amount: u64, memo: Option<RawString>) {
        unimplemented!()
    }
    #[action]
    fn getRow(account: AccountNumber) -> Option<Row> {
        unimplemented!()
    }
    #[action]
    fn init() {
        unimplemented!()
    }
}

fn sample() -> ServiceSchema {
    psio::from_ijson::<ServiceSchema>(SAMPLE).expect("the sample is a ServiceSchema")
}

/// The record's own layout is the specification's: Rust reads the text C++
/// wrote, writes the same text, and packs it to the same 1336 bytes.
#[test]
fn the_record_reads_and_writes_the_cpp_sample() {
    let schema = sample();
    assert_eq!(schema.service, "svc".parse::<AccountNumber>().unwrap());
    assert_eq!(psio::to_ijson(&schema), SAMPLE);
    let bytes = psio::to_pssz(&schema);
    assert_eq!(bytes.len(), 1336);
    psio::validate_pssz::<ServiceSchema>(&bytes).unwrap();
    assert_eq!(psio::from_pssz::<ServiceSchema>(&bytes).unwrap(), schema);
    // serde (the CLI reads schema files and HTTP replies with it) is the
    // same text.
    let through_serde: ServiceSchema = serde_json::from_str(SAMPLE).unwrap();
    assert_eq!(through_serde, schema);
    assert_eq!(serde_json::to_string(&schema).unwrap(), SAMPLE);
}

/// The schema the service macro builds for the same declaration is
/// equivalent to the C++ one, action by action and for the table.
#[test]
fn the_rust_built_schema_is_equivalent_to_the_cpp_sample() {
    let ours = service::Wrapper::schema();
    let theirs = sample();
    assert_eq!(ours.service, theirs.service);
    assert_eq!(
        ours.actions.keys().collect::<Vec<_>>(),
        theirs.actions.keys().collect::<Vec<_>>()
    );
    let contract =
        |what: &str, a: &psio::pssz::schema_ir::AnyType, b: &psio::pssz::schema_ir::AnyType| {
            let result = dynamic::equivalent(&ours.types, a, &theirs.types, b, Compare::Contract);
            assert!(result.ok, "{what}: {} at {}", result.reason, result.path);
        };
    for name in ["credit", "init"] {
        contract(
            name,
            &ours.actions[name].params,
            &theirs.actions[name].params,
        );
        assert_eq!(
            ours.actions[name].result.is_some(),
            theirs.actions[name].result.is_some()
        );
    }
    // `getRow`: C++ leaves the parameter unnamed (positional "0"), Rust
    // names it; the bytes are the same.
    let wire = dynamic::equivalent(
        &ours.types,
        &ours.actions["getRow"].params,
        &theirs.types,
        &theirs.actions["getRow"].params,
        Compare::Wire,
    );
    assert!(wire.ok, "getRow: {} at {}", wire.reason, wire.path);
    contract(
        "getRow result",
        ours.actions["getRow"].result.as_ref().unwrap(),
        theirs.actions["getRow"].result.as_ref().unwrap(),
    );
    assert!(ours.history.is_empty() && ours.merkle.is_empty());
    let ours_table = &ours.database.as_ref().unwrap()["service"][0];
    let theirs_table = &theirs.database.as_ref().unwrap()["service"][0];
    assert_eq!(ours_table.name, theirs_table.name);
    assert_eq!(ours_table.table, theirs_table.table);
    assert_eq!(ours_table.indexes, theirs_table.indexes);
    contract("Row", &ours_table.r#type, &theirs_table.r#type);

    // A Rust-built schema is a value of the record in both encodings.
    let text = psio::to_ijson(&ours);
    assert_eq!(psio::from_ijson::<ServiceSchema>(&text).unwrap(), ours);
    assert_eq!(
        psio::from_pssz::<ServiceSchema>(&psio::to_pssz(&ours)).unwrap(),
        ours
    );
}

/// The bytes of an action's arguments: the typed argument record, the
/// tuple of the parameters, and the schema-driven codec over the C++
/// schema all give the same.
#[test]
fn argument_values_have_one_encoding() {
    use psio::pssz::RawString;
    let theirs = sample();
    let bob: AccountNumber = "bob".parse().unwrap();
    let typed = psio::to_pssz(&service::action_structs::credit {
        to: bob,
        amount: 5,
        memo: None,
    });
    assert_eq!(typed, psio::to_pssz(&(bob, 5u64, None::<RawString>)));
    let handlers = psibase::schema_handlers();
    let by_cpp_schema = dynamic::json_to_pssz_with::<psio::IJson>(
        &theirs.types,
        &theirs.actions["credit"].params,
        br#"{"to":"bob","amount":5}"#,
        &handlers,
    )
    .unwrap();
    assert_eq!(typed, by_cpp_schema);
    let with_memo = psio::to_pssz(&service::action_structs::credit {
        to: bob,
        amount: 5,
        memo: Some(RawString::from(b"hi".to_vec())),
    });
    let (text, _) = dynamic::pssz_to_json_with::<psio::IJson>(
        &theirs.types,
        &theirs.actions["credit"].params,
        &with_memo,
        &handlers,
    )
    .unwrap();
    assert_eq!(text, r#"{"to":"bob","amount":5,"memo":"hi"}"#);
    assert_eq!(
        psio::to_pssz(&service::action_structs::init {}),
        psio::to_pssz(&())
    );
}

/// The dispatcher reads the current action through a view: the method and
/// the argument bytes of a packed `Action`.
#[test]
fn an_action_view_gives_the_method_and_the_argument_bytes() {
    use psibase::{Action, ActionPsszAccessors as _, MethodNumber, MethodNumberPsszAccessors as _};
    let action = Action {
        sender: "alice".parse().unwrap(),
        service: "svc".parse().unwrap(),
        method: MethodNumber::from("credit"),
        rawData: vec![1u8, 2, 3, 0, 255].into(),
    };
    let bytes = psio::to_pssz(&action);
    let view = psio::PsszView::<Action>::new(&bytes).unwrap();
    assert_eq!(view.method().value().get(), action.method.value);
    assert_eq!(view.rawData().bytes(), &action.rawData[..]);
    let empty = Action {
        rawData: Vec::new().into(),
        ..action
    };
    let bytes = psio::to_pssz(&empty);
    let view = psio::PsszView::<Action>::new(&bytes).unwrap();
    assert!(view.rawData().bytes().is_empty());
}

/// A service whose results are annotated, as C++ `TestService::TestResult`
/// declares them (`method(symbol, token, returns(utf8 | max<8>))`,
/// `method(names, count, returns(max<4> | element(utf8 | max<16>)))`).
mod annotated {
    #[psibase::service(name = "test-res", dispatch = false)]
    #[allow(non_snake_case, unused_variables)]
    pub mod service {
        #[action]
        #[psio(returns(max = 8))]
        fn symbol(token: u32) -> String {
            unimplemented!()
        }
        #[action]
        #[psio(returns(max = 4, element(max = 16)))]
        fn names(count: u32) -> Vec<String> {
            unimplemented!()
        }
    }
}

/// `#[psio(returns(...))]` on an action types its result: in the schema of
/// the service, for the service that writes it (`set_method_retval`) and
/// for a caller that reads it (`Caller::call`, `ChainResult::get`), which
/// all go through the action's `Method` (gofractally/psibase#2235).
#[test]
fn an_annotated_result_is_in_the_schema_and_is_what_a_caller_reads() {
    use annotated::service::action_structs::{names, symbol};
    use psio::interface::Method;
    use psio::pssz::schema_ir::AnyValue;

    let schema = annotated::service::Wrapper::schema();
    let resolve =
        |ty: &psio::pssz::schema_ir::AnyType| schema.types.resolve(ty).unwrap().value.clone();
    // UTF-8 of at most `max` bytes: the node C++ builds for
    // returns(utf8 | max<N>) (packages/psibase_tests/test/test_result.cpp).
    let utf8_max = |ty: &psio::pssz::schema_ir::AnyType| -> u64 {
        let AnyValue::Custom(custom) = resolve(ty) else {
            panic!("a custom type")
        };
        assert_eq!(custom.id, "utf8");
        let AnyValue::BoundedList(bytes) = resolve(&custom.r#type) else {
            panic!("a bounded list")
        };
        assert!(
            matches!(resolve(&bytes.r#type), AnyValue::Int(int) if int.bits == 8 && !int.isSigned)
        );
        bytes.maxCount as u64
    };
    assert_eq!(
        utf8_max(schema.actions["symbol"].result.as_ref().unwrap()),
        8
    );
    let AnyValue::BoundedList(list) = resolve(schema.actions["names"].result.as_ref().unwrap())
    else {
        panic!("the result of names is a bounded list")
    };
    assert_eq!(list.maxCount, 4);
    assert_eq!(utf8_max(&list.r#type), 16);

    // The service writes its result with the fast write: a value outside
    // returns(...) is written as it is, and the caller is what refuses it.
    // The validated write (`try_result_to_pssz`) refuses it at the service.
    assert_eq!(symbol::result_to_pssz(&"USD".to_string()).unwrap(), b"USD");
    let nine = symbol::result_to_pssz(&"123456789".to_string()).unwrap();
    assert_eq!(nine, b"123456789");
    assert!(symbol::result_from_pssz(&nine).is_err());
    assert!(symbol::try_result_to_pssz(&"123456789".to_string()).is_err());
    let two = vec!["alice".to_string(), "alice".to_string()];
    // One-byte offsets, where the plain list has four.
    assert_eq!(names::result_to_pssz(&two).unwrap().len(), 2 + 10);
    assert_eq!(psio::to_pssz(&two).len(), 2 * 4 + 10);
    let five = names::result_to_pssz(&vec![String::new(); 5]).unwrap();
    assert!(names::result_from_pssz(&five).is_err());
    assert!(names::try_result_to_pssz(&vec![String::new(); 5]).is_err());

    // The caller: what a callee that promises less may return is refused.
    assert_eq!(symbol::result_from_pssz(b"USD").unwrap(), "USD");
    assert!(symbol::result_from_pssz(b"123456789").is_err());
    assert!(symbol::result_from_pssz(b"ab\xff").is_err());
    assert_eq!(
        names::result_from_pssz(&names::result_to_pssz(&two).unwrap()).unwrap(),
        two
    );
    assert!(names::result_from_pssz(&psio::to_pssz(&two)).is_err());
}

mod rpc_names {
    #[psibase::service(name = "rpc-names", dispatch = false)]
    pub mod service {
        #[action]
        fn r#type() {}

        #[action]
        fn read_v2() {}

        // The old alphabet substituted q for _ and i for 2.
        #[action]
        fn readqvi() {}

        #[event(history)]
        fn r#move(id: u32) {}
    }
}

#[test]
fn rpc_identifiers_match_their_schema_and_numeric_callers() {
    use psibase::{method, NamedEvent, ServiceWrapper};
    use rpc_names::service::{event_structs::history, Wrapper};

    let schema = Wrapper::schema();
    assert!(schema.actions.contains_key("type"));
    assert!(schema.history.contains_key("move"));
    assert_eq!(Wrapper::pack().r#type().method, method!("type"));
    assert_eq!(history::r#move::name(), method!("move"));
    assert_eq!(Wrapper::pack().read_v2().method.to_string(), "read_v2");
    assert_ne!(
        Wrapper::pack().read_v2().method,
        Wrapper::pack().readqvi().method
    );
}

/// A token's name and a content id through `schema_handlers()`: the JSON
/// the schema-driven codec writes of a record that holds them is the JSON
/// the Rust type writes, and reads back to the same bytes. The numbers and
/// texts here are the ones `libraries/psibase/common/tests/leaf_types.cpp`
/// (C++ `psibase_types()`) and `packages/user/Supervisor/ui/src/host/
/// pql.test.ts` (the browser host's table) hold: one value, three readers.
#[test]
fn a_token_name_and_a_content_id_are_their_texts_through_a_schema() {
    use psibase::services::token_types::{ContentId, TokenName};

    #[derive(
        Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
    )]
    struct Named {
        issuer: AccountNumber,
        name: TokenName,
        icon: ContentId,
    }

    // 1, raw, sha2-256, 32 bytes: 0, 1, 2 ... 31.
    let mut handle = [0u8; 36];
    handle[..4].copy_from_slice(&[1, 0x55, 0x12, 32]);
    for (i, b) in handle[4..].iter_mut().enumerate() {
        *b = i as u8;
    }
    const ICON: &str = "bafkreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4";
    const NAME: u64 = 13531888208054955;
    const PSSZ: &str = concat!(
        "34",
        "000000004ca1ba48",
        "ab0ac83d2e133000",
        "01551220000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"
    );
    let value = Named {
        issuer: "mybank".parse().unwrap(),
        name: TokenName::from_exact("usd-savings").unwrap(),
        icon: ContentId::new(handle),
    };
    assert_eq!(value.name.value, NAME);
    let typed = psio::to_ijson(&value);
    assert_eq!(
        typed,
        format!(r#"{{"issuer":"mybank","name":"usd-savings","icon":"{ICON}"}}"#)
    );
    assert_eq!(psio::from_ijson::<Named>(&typed).unwrap(), value);

    let (schema, root) = psio::pssz::schema_ir::schema_for::<Named>().unwrap();
    let handlers = psibase::schema_handlers();
    let bytes = psio::to_pssz(&value);
    // The record's one header byte, then the account's 8 bytes, the
    // name's 8 and the content id's 36, inline.
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    assert_eq!(hex(&bytes), PSSZ);
    let (text, _) =
        dynamic::pssz_to_json_with::<psio::IJson>(&schema, &root, &bytes, &handlers).unwrap();
    assert_eq!(text, typed);
    assert_eq!(
        dynamic::json_to_pssz_with::<psio::IJson>(&schema, &root, typed.as_bytes(), &handlers)
            .unwrap(),
        bytes
    );

    // Text that is no name, and text that is no content id, is no value:
    // through the schema as for the type.
    let with = |from: &str, to: &str| {
        let text = typed.replacen(from, to, 1);
        assert_ne!(text, typed);
        assert!(psio::from_ijson::<Named>(&text).is_err(), "typed: {text}");
        assert!(
            dynamic::json_to_pssz_with::<psio::IJson>(&schema, &root, text.as_bytes(), &handlers)
                .is_err(),
            "by schema: {text}"
        );
    };
    // A NUMBER THAT IS NO NAME'S CODE is written as its number,
    // `#<decimal digits>`, never as the text it decodes to, which is
    // another name's: 1099522116011 decodes to "usd" and is not the code
    // of "usd" (10488235). 0 is no name either. `#<digits>` is not read:
    // only a name's text is a value. (The same number and text as the C++
    // and browser tests.)
    assert_eq!(psio::compress_name::number_to_name(1099522116011), "usd");
    assert_eq!(psio::compress_name::name_to_number("usd"), 10488235);
    for (number, written) in [
        (1099522116011u64, "#1099522116011"),
        (0, "#0"),
        (u64::MAX, "#18446744073709551615"),
    ] {
        let stray = Named {
            issuer: "mybank".parse().unwrap(),
            name: TokenName::new(number),
            icon: ContentId::new(handle),
        };
        assert_eq!(stray.name.text(), None);
        let expected = typed.replacen("usd-savings", written, 1);
        assert_eq!(psio::to_ijson(&stray), expected);
        assert_eq!(stray.name.to_string(), written);
        assert_eq!(
            serde_json::to_string(&stray.name).unwrap(),
            format!("\"{written}\"")
        );
        let (text, _) = dynamic::pssz_to_json_with::<psio::IJson>(
            &schema,
            &root,
            &psio::to_pssz(&stray),
            &handlers,
        )
        .unwrap();
        assert_eq!(text, expected);
        with("usd-savings", written);
    }
    for bad in ["#10488235", "#", "1099522116011"] {
        with("usd-savings", bad);
    }
    for bad in ["USD", "1usd", "usd--savings", "abcdefghijklmnopqrs", ""] {
        with("usd-savings", bad);
    }
    // The record under the id is not the value either.
    with(r#""usd-savings""#, &format!(r#"{{"value":"{NAME}"}}"#));
    let hex = hex(&handle);
    let upper = ICON.to_uppercase();
    // (The last: another codec than raw and dag-pb, written as a content id is.)
    for bad in [
        hex.as_str(),
        "bafk",
        upper.as_str(),
        "",
        "bafyreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4",
    ] {
        with(ICON, bad);
    }
}

/// A DECIMAL (an amount with its decimal places) is its decimal number
/// through a schema, as typed code writes it: `"12.5000"`, never the record
/// under the id.
///
/// THE FAULT this keeps out: no table knew the id `Decimal`, so a reader
/// that has only a schema and bytes (the terminal's host and the browser's
/// for a compiled answer, the node's text door for every page and script)
/// wrote `{"quantity":{"value":125000},"precision":4}` where the typed
/// reader has `"12.5000"`.
///
/// One value, three readers: the same record, bytes and text are in the C++
/// test of `psibase_types()` (libraries/psibase/common/tests/
/// rust_twins.cpp, over the fixture's decimals) and in the browser host's
/// test (packages/user/Supervisor/ui/src/host/pql.test.ts, which has the
/// schema this test derives, as `psio::to_ijson` writes it).
#[test]
fn a_decimal_is_its_decimal_number_through_a_schema() {
    use psibase::services::token_types::{Decimal, Precision, Quantity};

    #[derive(
        Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
    )]
    struct Priced {
        nothing: Decimal,
        small: Decimal,
        price: Decimal,
        most: Decimal,
    }
    let decimal = |quantity: u64, places: u8| {
        Decimal::new(Quantity::new(quantity), Precision::new(places).unwrap())
    };
    // Nothing; fewer digits than places (zeros after the point that the
    // quantity does not have); a fraction that ends in zeros; the largest
    // quantity at the most places.
    let value = Priced {
        nothing: decimal(0, 0),
        small: decimal(5, 4),
        price: decimal(12_5000, 4),
        most: decimal(u64::MAX, 8),
    };
    const TEXT: &str =
        r#"{"nothing":"0","small":"0.0005","price":"12.5000","most":"184467440737.09551615"}"#;
    let typed = psio::to_ijson(&value);
    assert_eq!(typed, TEXT);
    assert_eq!(psio::from_ijson::<Priced>(&typed).unwrap(), value);
    assert_eq!(psio::to_json(&value), typed);

    let (schema, root) = psio::pssz::schema_ir::schema_for::<Priced>().unwrap();
    let handlers = psibase::schema_handlers();
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    let bytes = psio::to_pssz(&value);
    assert_eq!(hex(&bytes), PRICED_PSSZ);
    // (The schema the browser host's test holds: `PRICED` in pql.test.ts.)
    assert_eq!(psio::to_ijson(&schema), PRICED_SCHEMA);
    let by_schema = |bytes: &[u8]| {
        dynamic::pssz_to_json_with::<psio::IJson>(&schema, &root, bytes, &handlers)
            .map(|(text, _)| text)
    };
    let to_bytes = |text: &str| {
        dynamic::json_to_pssz_with::<psio::IJson>(&schema, &root, text.as_bytes(), &handlers)
    };
    assert_eq!(by_schema(&bytes).unwrap(), typed);
    assert_eq!(to_bytes(&typed).unwrap(), bytes);
    assert_eq!(
        dynamic::pssz_to_json_with::<psio::Json>(&schema, &root, &bytes, &handlers)
            .unwrap()
            .0,
        typed
    );
    assert_eq!(
        dynamic::json_to_pssz_with::<psio::Json>(&schema, &root, typed.as_bytes(), &handlers)
            .unwrap(),
        bytes
    );
    // Without the handler it is the record: what every reader had.
    let mut without = psibase::schema_handlers();
    assert!(without.contains("Decimal"));
    without = psio::pssz::dynamic::json::CustomHandlers::new();
    let record = dynamic::pssz_to_json_with::<psio::IJson>(&schema, &root, &bytes, &without)
        .unwrap()
        .0;
    assert!(
        record.contains(r#""price":{"quantity":{"value":125000},"precision":4}"#),
        "{record}"
    );

    // Every spelling `FromStr` reads is read by the schema, to the same
    // bytes: a missing whole part, a trailing point, leading zeros. The
    // digits after the point are the places.
    let with = |to: &str| typed.replacen(r#""12.5000""#, to, 1);
    for (spelled, quantity, places) in [
        (".5", 5, 1),
        ("5.", 5, 0),
        ("007", 7, 0),
        ("01.50", 150, 2),
        ("12.5", 125, 1),
    ] {
        let text = with(&format!(r#""{spelled}""#));
        let read = psio::from_ijson::<Priced>(&text).unwrap();
        assert_eq!(read.price, decimal(quantity, places), "{spelled}");
        assert_eq!(to_bytes(&text).unwrap(), psio::to_pssz(&read), "{spelled}");
    }

    // What is no decimal number is no value, by the schema as for the type:
    // an empty text, a point alone, two points, a sign, a space, an
    // exponent, hex, a letter, digits of another script, a ninth place, and
    // one more than a quantity holds (at no places and at eight).
    for bad in [
        "",
        ".",
        "1.2.3",
        "+1",
        "-1",
        " 1",
        "1 ",
        "1e3",
        "0x10",
        "1a",
        "\u{0661}",
        "0.123456789",
        "18446744073709551616",
        "184467440737.09551616",
    ] {
        let text = with(&format!(r#""{bad}""#));
        assert!(psio::from_ijson::<Priced>(&text).is_err(), "typed: {bad:?}");
        assert!(to_bytes(&text).is_err(), "by schema: {bad:?}");
    }
    // The record under the id, and a bare number, are not the value either.
    for bad in [r#"{"quantity":{"value":125000},"precision":4}"#, "125000"] {
        let text = with(bad);
        assert!(psio::from_ijson::<Priced>(&text).is_err(), "typed: {bad}");
        assert!(to_bytes(&text).is_err(), "by schema: {bad}");
    }

    // More places than 8 are no decimal: the bytes are refused, typed and by
    // the schema, in the words of `Precision`'s invariant (C++ has the same).
    let one = psio::to_pssz(&decimal(15, 1));
    assert_eq!(hex(&one), "020201080f00000000000000");
    let mut nine = one.clone();
    nine[2] = 9;
    let (alone, alone_root) = psio::pssz::schema_ir::schema_for::<Decimal>().unwrap();
    assert_eq!(
        dynamic::pssz_to_json_with::<psio::IJson>(&alone, &alone_root, &one, &handlers)
            .unwrap()
            .0,
        r#""1.5""#
    );
    assert!(psio::from_pssz::<Decimal>(&nine).is_err());
    let refused = dynamic::pssz_to_json_with::<psio::IJson>(&alone, &alone_root, &nine, &handlers)
        .unwrap_err();
    assert!(
        refused
            .what()
            .contains("Value 9 outside allowed Precision range: 0 to 8"),
        "{}",
        refused.what()
    );
}

/// A service with an amount among the members of an event.
mod shop {
    #[psibase::service(name = "shop", dispatch = false)]
    #[allow(unused_variables)]
    pub mod service {
        use psibase::services::token_types::Decimal;
        use psibase::AccountNumber;

        #[action]
        fn init() {
            unimplemented!()
        }

        #[event(history)]
        fn sold(buyer: AccountNumber, price: Decimal) {}
    }
}

/// AN AMOUNT AMONG AN EVENT'S MEMBERS is its decimal number too, wherever an
/// event is read by its schema with the type table (the Events service and
/// traces in C++, the terminal's host in Rust): one spelling of a decimal for
/// every reader of the table.
///
/// THE FAULT this keeps out, besides the record in place of the number: no
/// Rust service could declare such an event at all. An event's record
/// derives `Debug` and `Clone`, and `Decimal` had neither.
///
/// The C++ twin declares the same event on a service and reads the same
/// bytes through `psibase_types()`: "A Decimal among an event's members" in
/// libraries/psibase/common/tests/rust_twins.cpp.
#[test]
fn a_decimal_among_an_events_members_is_its_decimal_number() {
    use psibase::services::token_types::{Decimal, Precision, Quantity};
    use shop::service::{event_structs::history::sold, Wrapper};

    let schema = Wrapper::schema();
    let event = &schema.history["sold"].r#type;
    let handlers = psibase::schema_handlers();
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };

    let value = sold {
        buyer: "alice".parse().unwrap(),
        price: Decimal::new(Quantity::new(12_5000), Precision::new(4).unwrap()),
    };
    let bytes = psio::to_pssz(&value);
    assert_eq!(hex(&bytes), SOLD_PSSZ);
    const TEXT: &str = r#"{"buyer":"alice","price":"12.5000"}"#;
    // Typed, the record writes the same text; and says what it holds.
    assert_eq!(psio::to_ijson(&value), TEXT);
    let said = format!("{:?}", value.clone());
    assert!(
        said.ends_with("price: Decimal(12.5000, precision 4) }"),
        "{said}"
    );
    assert_eq!(
        dynamic::pssz_to_json_with::<psio::IJson>(&schema.types, event, &bytes, &handlers)
            .unwrap()
            .0,
        TEXT
    );
    assert_eq!(
        dynamic::json_to_pssz_with::<psio::IJson>(&schema.types, event, TEXT.as_bytes(), &handlers)
            .unwrap(),
        bytes
    );
    assert_eq!(
        dynamic::pssz_to_json_with::<psio::Json>(&schema.types, event, &bytes, &handlers)
            .unwrap()
            .0,
        TEXT
    );
    assert_eq!(
        dynamic::json_to_pssz_with::<psio::Json>(&schema.types, event, TEXT.as_bytes(), &handlers)
            .unwrap(),
        bytes
    );
}

/// The bytes of the event above: the record's header and where its price
/// is, the buyer, then the decimal.
const SOLD_PSSZ: &str = "0900000000008f1709090202040848e8010000000000";

/// The bytes of `Priced` in the test above: the record's header and where
/// each of its four members is, then each decimal (its own header, where its
/// quantity is, its places, the quantity's header and number).
const PRICED_PSSZ: &str = "0404101c280202000800000000000000000202040805000000000000000202040848e801000000000002020808ffffffffffffffff";

/// The schema Rust derives for `Priced`, as `psio::to_ijson` writes it. The
/// places are a custom type of their own (`Precision`) under `Decimal`: no
/// table has it, and none needs it, since the handler of `Decimal` reads the
/// whole record.
const PRICED_SCHEMA: &str = r#"{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Priced","type":{"value":{"Object":{"members":[{"name":"nothing","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"small","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"price","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"most","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Decimal","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"quantity","type":{"value":{"Type":{"type":"Quantity"}}},"attributes":[]},{"name":"precision","type":{"value":{"Type":{"type":"Precision"}}},"attributes":[]}],"attributes":[]}}},"id":"Decimal"}}},"attributes":[]},{"name":"Quantity","type":{"value":{"Object":{"members":[{"name":"value","type":{"value":{"Type":{"type":"@3"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"@3","type":{"value":{"Int":{"bits":64,"isSigned":false}}},"attributes":[]},{"name":"Precision","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":8,"isSigned":false}}},"id":"Precision"}}},"attributes":[]}],"ir_version":1}"#;

/// An amount, a volume and a tag through `schema_handlers()`: each is its
/// decimal digits in a string, as the Rust type writes it, and reads back
/// to the same bytes; what the type's reader refuses, the schema's refuses.
/// The numbers and texts here are the ones `libraries/psibase/common/tests/
/// leaf_types.cpp` (C++ `psibase_types()`) and `packages/user/Supervisor/ui/
/// src/host/pql.test.ts` (the browser host's table) hold: one value, three
/// readers.
///
/// THE FAULT this keeps out: with no handler for the id, the node's text
/// door answered a `Volume` as a JSON number (a reader that holds numbers
/// as floats loses its digits above 2^53) and an `Amount` or a `Tag` as a
/// bare number where typed code writes a string.
#[test]
fn an_amount_a_volume_and_a_tag_are_their_digits_in_a_string_through_a_schema() {
    use psibase::services::tokens::{Amount, Tag, Volume};

    #[derive(
        Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
    )]
    struct Sums {
        amount: Amount,
        volume: Volume,
        tag: Tag,
    }

    // The largest of each but the tag, which is "0" for none: every one of
    // the first two is far above 2^53.
    const AMOUNT: &str = "18446744073709551615";
    const VOLUME: &str = "340282366920938463463374607431768211455";
    const PSSZ: &str = concat!(
        "20",
        "ffffffffffffffff",
        "ffffffffffffffffffffffffffffffff",
        "0000000000000000"
    );
    let value = Sums {
        amount: Amount(u64::MAX),
        volume: Volume(u128::MAX),
        tag: Tag::NONE,
    };
    let typed = psio::to_ijson(&value);
    assert_eq!(
        typed,
        format!(r#"{{"amount":"{AMOUNT}","volume":"{VOLUME}","tag":"0"}}"#)
    );
    assert_eq!(psio::from_ijson::<Sums>(&typed).unwrap(), value);
    // (serde writes the same.)
    assert_eq!(
        serde_json::to_string(&(value.amount, value.volume, value.tag)).unwrap(),
        format!(r#"["{AMOUNT}","{VOLUME}","0"]"#)
    );

    let (schema, root) = psio::pssz::schema_ir::schema_for::<Sums>().unwrap();
    let handlers = psibase::schema_handlers();
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    let unhex = |text: &str| -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    };
    let bytes = psio::to_pssz(&value);
    // The record's one header byte, then 8, 16 and 8 bytes, inline.
    assert_eq!(hex(&bytes), PSSZ);
    let by_schema = |bytes: &[u8]| {
        dynamic::pssz_to_json_with::<psio::IJson>(&schema, &root, bytes, &handlers)
            .unwrap()
            .0
    };
    let to_bytes = |text: &str| {
        dynamic::json_to_pssz_with::<psio::IJson>(&schema, &root, text.as_bytes(), &handlers)
    };
    assert_eq!(by_schema(&bytes), typed);
    assert_eq!(to_bytes(&typed).unwrap(), bytes);
    // In plain JSON as in interoperable JSON: the same strings. (Plain
    // JSON writes a bare 128-bit integer as a number, which is where a
    // volume lost its digits.)
    assert_eq!(psio::to_json(&value), typed);
    assert_eq!(
        dynamic::pssz_to_json_with::<psio::Json>(&schema, &root, &bytes, &handlers)
            .unwrap()
            .0,
        typed
    );
    assert_eq!(
        dynamic::json_to_pssz_with::<psio::Json>(&schema, &root, typed.as_bytes(), &handlers)
            .unwrap(),
        bytes
    );

    // Other values: small ones, the first number a float does not hold
    // (2^53 + 1), and a tag that is one.
    const SMALL: &str = concat!(
        "20",
        "3930000000000000",
        "01000000000020000000000000000000",
        "0700000000000000"
    );
    let small = r#"{"amount":"12345","volume":"9007199254740993","tag":"7"}"#;
    assert_eq!(by_schema(&unhex(SMALL)), small);
    assert_eq!(hex(&to_bytes(small).unwrap()), SMALL);
    assert_eq!(
        psio::from_ijson::<Sums>(small).unwrap(),
        Sums {
            amount: Amount(12345),
            volume: Volume((1 << 53) + 1),
            tag: Tag(7),
        }
    );

    // What is not the digits of a number written once is no value: through
    // the schema as for the type. `from` is the member's whole value in
    // `typed`, quotes included.
    let with = |from: &str, to: &str| {
        let text = typed.replacen(from, to, 1);
        assert_ne!(text, typed);
        assert!(psio::from_ijson::<Sums>(&text).is_err(), "typed: {text}");
        assert!(to_bytes(&text).is_err(), "by schema: {text}");
    };
    // An empty text, a leading zero, a sign, a space, a fraction, an
    // exponent, hex, digits of another script, a letter.
    const NOT_DIGITS: [&str; 13] = [
        "", "00", "01", "+1", "-1", "-0", " 1", "1 ", "1.0", "1e3", "0x10", "\u{0661}", "1a",
    ];
    for (member, more) in [
        // 2^64, and a number of 21 digits.
        (
            format!(r#""{AMOUNT}""#),
            ["18446744073709551616", "100000000000000000000"],
        ),
        // 2^128, and a number of 40 digits.
        (
            format!(r#""{VOLUME}""#),
            [
                "340282366920938463463374607431768211456",
                "1000000000000000000000000000000000000000",
            ],
        ),
        (
            r#""tag":"0""#.to_string(),
            ["18446744073709551616", "100000000000000000000"],
        ),
    ] {
        let quoted = |bad: &str| {
            if member.starts_with(r#""tag""#) {
                format!(r#""tag":"{bad}""#)
            } else {
                format!(r#""{bad}""#)
            }
        };
        for bad in NOT_DIGITS.iter().chain(more.iter()) {
            with(&member, &quoted(bad));
        }
        // A bare number is not the value either: a reader is never given
        // sometimes a number and sometimes a string.
        let bare = quoted("5").replace(r#""5""#, "5");
        with(&member, &bare);
    }
}

/// A TRANSFER'S NUMBER (`Seq`) through a schema: its digits in a string,
/// as typed code writes it, for a value above 2^63 (which a reader that
/// took the 8 bytes for a signed number would write as a negative one).
/// The same value and text as C++ `leaf_types.cpp` ("Seq: its digits in a
/// string through psibase_types()") and the browser host's `pql.test.ts`.
///
/// THE FAULT this keeps out: with no handler for the id `Seq`, the node's
/// text door writes a bare number where typed code writes a string.
#[test]
fn a_seq_is_its_digits_in_a_string_through_a_schema() {
    use psibase::services::tokens::Seq;

    #[derive(
        Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
    )]
    struct Numbered {
        seq: Seq,
    }
    let value = Numbered {
        seq: Seq(0xf000_0000_0000_0007),
    };
    let typed = r#"{"seq":"17293822569102704647"}"#;
    assert_eq!(psio::to_ijson(&value), typed);
    assert_eq!(psio::from_ijson::<Numbered>(typed).unwrap(), value);

    let (schema, root) = psio::pssz::schema_ir::schema_for::<Numbered>().unwrap();
    let handlers = psibase::schema_handlers();
    let bytes = psio::to_pssz(&value);
    // The record's one header byte, then the number's 8 bytes, low first.
    assert_eq!(
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        "0807000000000000f0"
    );
    // (The schema the browser host's test holds: `NUMBERED` in pql.test.ts.)
    assert_eq!(
        psio::to_ijson(&schema),
        r#"{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Numbered","type":{"value":{"Object":{"members":[{"name":"seq","type":{"value":{"Type":{"type":"Seq"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Seq","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":64,"isSigned":false}}},"id":"Seq"}}},"attributes":[]}],"ir_version":1}"#
    );
    assert_eq!(
        dynamic::pssz_to_json_with::<psio::IJson>(&schema, &root, &bytes, &handlers)
            .unwrap()
            .0,
        typed
    );
    let to_bytes = |text: &str| {
        dynamic::json_to_pssz_with::<psio::IJson>(&schema, &root, text.as_bytes(), &handlers)
    };
    assert_eq!(to_bytes(typed).unwrap(), bytes);
    // A bare number, a leading zero and nothing are no Seq.
    for bad in [r#"{"seq":7}"#, r#"{"seq":"07"}"#, r#"{"seq":""}"#] {
        assert!(psio::from_ijson::<Numbered>(bad).is_err(), "typed: {bad}");
        assert!(to_bytes(bad).is_err(), "by schema: {bad}");
    }
}

/// A hash of 32 bytes (`Checksum256`) through a schema: its 64 hex digits
/// in a string, in plain JSON and in I-JSON, as typed code writes it. The
/// same value and text as C++ `leaf_types.cpp` ("Checksum256: its 64 hex
/// digits through psibase_types()"); the schema is the one the browser
/// host's `pql.test.ts` holds (`HASHED`).
#[test]
fn a_checksum256_is_its_64_hex_digits_through_a_schema() {
    use psibase::Checksum256;
    use psio::pssz::dynamic::transcode::JsonTranscoder;

    #[derive(
        Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
    )]
    struct Hashed {
        id: Checksum256,
    }
    const UPPER: &str = "F0F7FE050C131A21282F363D444B525960676E757C838A91989FA6ADB4BBC2C9";
    let value = Hashed {
        id: std::array::from_fn(|i| 0xf0u8.wrapping_add(7 * i as u8)).into(),
    };
    let typed = format!(r#"{{"id":"{UPPER}"}}"#);
    assert_eq!(psio::to_ijson(&value), typed);
    assert_eq!(psio::to_json(&value), typed);

    let (schema, root) = psio::pssz::schema_ir::schema_for::<Hashed>().unwrap();
    let handlers = psibase::schema_handlers();
    let bytes = psio::to_pssz(&value);
    assert_eq!(
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        format!("20{}", UPPER.to_ascii_lowercase())
    );
    assert_eq!(
        psio::to_ijson(&schema),
        r#"{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Hashed","type":{"value":{"Object":{"members":[{"name":"id","type":{"value":{"Type":{"type":"Checksum256"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Checksum256","type":{"value":{"Custom":{"type":{"value":{"Custom":{"type":{"value":{"Array":{"type":{"value":{"Type":{"type":"@2"}}},"len":32}}},"id":"hex"}}},"id":"Checksum256"}}},"attributes":[]},{"name":"@2","type":{"value":{"Int":{"bits":8,"isSigned":false}}},"attributes":[]}],"ir_version":1}"#
    );

    fn both<F: psio::json::JsonFormat>(
        schema: &psio::pssz::schema_ir::Schema,
        root: &psio::pssz::schema_ir::AnyType,
        handlers: &dynamic::CustomHandlers,
        bytes: &[u8],
        typed: &str,
    ) {
        let written = dynamic::pssz_to_json_with::<F>(schema, root, bytes, handlers)
            .unwrap()
            .0;
        assert_eq!(written, typed);
        let direct = JsonTranscoder::new::<F>(schema, root, Some(handlers))
            .unwrap()
            .to_json(bytes)
            .unwrap();
        assert_eq!(direct, typed);
        let read =
            |text: &str| dynamic::json_to_pssz_with::<F>(schema, root, text.as_bytes(), handlers);
        assert_eq!(read(typed).unwrap(), bytes);
        assert_eq!(read(&typed.to_ascii_lowercase()).unwrap(), bytes);
        let numbers: Vec<String> = bytes[1..].iter().map(u8::to_string).collect();
        for bad in [
            format!(r#"{{"id":"{}"}}"#, &UPPER[2..]),
            format!(r#"{{"id":"{UPPER}00"}}"#),
            format!(r#"{{"id":"0x{UPPER}"}}"#),
            format!(r#"{{"id":"G{}"}}"#, &UPPER[1..]),
            r#"{"id":""}"#.to_string(),
            format!(r#"{{"id":[{}]}}"#, numbers.join(",")),
        ] {
            assert!(read(&bad).is_err(), "by schema: {bad}");
        }
    }
    both::<psio::Json>(&schema, &root, &handlers, &bytes, &typed);
    both::<psio::IJson>(&schema, &root, &handlers, &bytes, &typed);

    let numbers: Vec<String> = bytes[1..].iter().map(u8::to_string).collect();
    assert_eq!(
        dynamic::pssz_to_json::<psio::Json>(&schema, &root, &bytes)
            .unwrap()
            .0,
        format!(r#"{{"id":[{}]}}"#, numbers.join(","))
    );
}
