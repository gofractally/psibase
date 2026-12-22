//! EVERY FIELD THE SERVICE'S QUERIES HAD AS GRAPHQL TEXT IS STILL PUBLISHED
//! (gofractally/psibase#3079). `schema_before.graphql` is the schema the
//! service answered at `GET /graphql` while it parsed query text itself
//! (async-graphql, at 006a02545b), as it was written; the schema compared
//! with it is the one `serveSys` publishes now (`serve_pql`).
//!
//! Four things are written differently, and nothing else may be:
//! * a 64-bit integer is `UInt64` or `Int64` where it was `Int` (a number
//!   in JSON, as it was);
//! * a block's time is `DateTime` where it was `DateTimeSeconds_u32` (the
//!   same text);
//! * a field that can refuse (`CAN_REFUSE`) may be null: it is null
//!   beside its refusal, where the whole answer's data was;
//! * `block` of a `billedHistory` node is the event's block
//!   (`EventBlockInfo`: its number and time), as `INTERFACE.md` has it
//!   and Explorer asks for it. The text schema said `Int!`: the record's
//!   own `block` hid the event's, and the engine answered neither (an
//!   empty object for `block`, a refusal for `block { blockNum }`).
//!
//! The schema's text at `GET /graphql` is no longer the service's: the
//! network's http service writes it from what the service publishes at
//! `/pql-schema`. The second test holds that text to the same fields, so
//! what a reader is handed there is what the first test compared.

use std::collections::BTreeMap;

const BEFORE: &str = include_str!("schema_before.graphql");

const CAN_REFUSE: [&str; 9] = [
    "diskCost",
    "diskQuote",
    "diskAccount",
    "candles",
    "diskHistory",
    "userResources",
    "billedHistory",
    "blockUsageHistory",
    "resourceProviders",
];

/// The object types of a schema's text: each field's name, and its
/// arguments and type as written, without spaces.
fn fields_of(sdl: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut types: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current = None;
    let mut described = false;
    for line in sdl.lines().map(str::trim) {
        if line.starts_with("\"\"\"") {
            // (a description of one line opens and closes on it)
            if !(line.len() >= 6 && line.ends_with("\"\"\"")) {
                described = !described;
            }
        } else if described || line.is_empty() || line.starts_with('"') {
        } else if let Some(name) = line.strip_prefix("type ") {
            let name = name.trim_end_matches('{').trim().to_string();
            types.entry(name.clone()).or_default();
            current = Some(name);
        } else if line == "}" {
            current = None;
        } else if let Some(name) = &current {
            let (field, rest) = line.split_at(line.find(['(', ':']).expect("a field"));
            types
                .get_mut(name)
                .unwrap()
                .insert(field.to_string(), rest.replace(' ', ""));
        }
    }
    types
}

#[test]
fn every_field_the_text_schema_had_is_published() {
    let before = fields_of(BEFORE);
    let now = fields_of(&psibase::pql_sdl::<crate::rpc::Query>());
    // (what was read of the file is the whole of it)
    assert_eq!(before.len(), 33, "object types before");
    assert_eq!(before["Query"].len(), 23, "query fields before");
    assert_eq!(before.values().map(BTreeMap::len).sum::<usize>(), 295);

    let mut lost = Vec::new();
    for (name, fields) in &before {
        for (field, was) in fields {
            let Some(is) = now.get(name).and_then(|fields| fields.get(field)) else {
                lost.push(format!("{name}.{field}{was}: not published"));
                continue;
            };
            let is = is
                .replace("UInt64", "Int")
                .replace("Int64", "Int")
                .replace("DateTime", "DateTimeSeconds_u32");
            let may_refuse = name == "Query" && CAN_REFUSE.contains(&field.as_str());
            let events_block = (name.as_str(), field.as_str(), is.as_str())
                == ("BilledEventWithBlockContext", "block", ":EventBlockInfo!");
            if is != *was
                && !(may_refuse && Some(is.as_str()) == was.strip_suffix('!'))
                && !events_block
            {
                lost.push(format!("{name}.{field}{was}: published as {field}{is}"));
            }
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// The differences of two schemas' fields, each named.
fn differences(
    a: &BTreeMap<String, BTreeMap<String, String>>,
    b: &BTreeMap<String, BTreeMap<String, String>>,
    [a_is, b_is]: [&str; 2],
) -> Vec<String> {
    let mut said = Vec::new();
    for (one, other, whose) in [(a, b, a_is), (b, a, b_is)] {
        for (name, fields) in one {
            for (field, written) in fields {
                match other.get(name).and_then(|fields| fields.get(field)) {
                    None => said.push(format!("{name}.{field}{written}: only {whose}")),
                    Some(theirs) if theirs != written && whose == a_is => {
                        said.push(format!("{name}.{field}: {written} {a_is}, {theirs} {b_is}"))
                    }
                    _ => {}
                }
            }
        }
    }
    said
}

#[psibase::test_case(packages("VirtualServer"))]
fn the_schema_text_a_reader_is_handed_has_the_same_fields(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::ServiceWrapper;
    let reply = chain.get(crate::Wrapper::SERVICE, "/graphql")?;
    assert_eq!(
        (reply.status, reply.contentType.as_str()),
        (200, "text/plain")
    );
    let handed = fields_of(std::str::from_utf8(&reply.body).expect("text"));
    let published = fields_of(&psibase::pql_sdl::<crate::rpc::Query>());
    let said = differences(&handed, &published, ["at GET /graphql", "published"]);
    assert!(said.is_empty(), "{}", said.join("\n"));
    Ok(())
}
