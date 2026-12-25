//! NO ACCOUNT OF A LIVE ANSWER IS LEFT UNNAMED BY FORGETTING IT
//! (gofractally/psibase#2608). The plugin names the accounts of what a
//! live query is answered from by ONE table (`named::TABLE`: for each
//! record, which members are accounts, which hold records, which are
//! text). This holds the table to the schema the plugin publishes:
//!
//! - every record of the schema has an entry (the pages of a list
//!   excepted: their members are rows and cursors);
//! - every member that is text in the schema is listed, as an account or
//!   as text, and not as both;
//! - every member that is a record is listed as `inside`: the accounts
//!   in it are named with it;
//! - the table lists nothing the schema has not.
//!
//! The fault this catches: a member added to a record of the live schema
//! (or a record added to it) that is an account, answered as the `#` text
//! of a hashed account's number because nobody said what it is. Seen red
//! with `Activity`'s `by` taken out of its entry ("Activity.by is text in
//! the schema: say in named::TABLE whether it is an account or text").

use psio::graphql::schema::FieldType;
use std::collections::BTreeSet;
use tokens_client_plugin::live::Root;
use tokens_client_plugin::named::TABLE;

/// A member's name as the schema has it.
fn camel(member: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in member.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// What a member holds, whether one, a list or one that may be missing.
fn held(ty: &FieldType) -> &FieldType {
    match ty {
        FieldType::Option(inner) | FieldType::List(inner) => held(inner),
        other => other,
    }
}

/// The members of the pages of a list, which hold no account: a
/// connection, an edge, and the two ends of a page.
const PAGES: [&[&str]; 3] = [
    &["edges", "nodes", "pageInfo"],
    &["cursor", "node"],
    &["endCursor", "hasNextPage", "hasPreviousPage", "startCursor"],
];

#[test]
fn every_member_of_the_live_schema_is_said_to_be_an_account_or_not() {
    let schema = psio::graphql::schema_of::<Root>().unwrap();
    let mut faults: Vec<String> = Vec::new();
    for (index, object) in schema.objects.iter().enumerate() {
        // (The root's fields are the reads; `user` is the host's word.)
        if index == schema.query as usize {
            continue;
        }
        let fields: Vec<_> = object.slots.iter().flatten().collect();
        let Some(entry) = TABLE.iter().find(|entry| entry.record == object.name) else {
            let members: BTreeSet<&str> = fields.iter().map(|f| f.name.as_str()).collect();
            let page = PAGES
                .iter()
                .any(|page| members == page.iter().copied().collect());
            if !page {
                faults.push(format!(
                    "{} is a record of the schema with no entry in named::TABLE",
                    object.name
                ));
            }
            continue;
        };
        for field in &fields {
            let listed = |members: &[&str]| members.iter().any(|m| camel(m) == field.name);
            let (account, inside, text) = (
                listed(entry.accounts),
                listed(entry.inside),
                listed(entry.text),
            );
            let at = format!("{}.{}", object.name, field.name);
            match held(&field.ty) {
                FieldType::Leaf { name, .. } if name == "String" => {
                    if account == text || inside {
                        faults.push(format!(
                            "{at} is text in the schema: say in named::TABLE whether it is an account or text"
                        ));
                    }
                }
                FieldType::Leaf { .. } => {
                    if account || inside || text {
                        faults.push(format!(
                            "{at} is no text and no record: named::TABLE lists it"
                        ));
                    }
                }
                FieldType::Object(_) => {
                    if !inside || account || text {
                        faults.push(format!(
                            "{at} is a record in the schema: list it as `inside` in named::TABLE"
                        ));
                    }
                }
                other => faults.push(format!(
                    "{at} is {other:?}: named::TABLE has no word for it"
                )),
            }
        }
        for member in entry.accounts.iter().chain(entry.inside).chain(entry.text) {
            if !fields.iter().any(|f| f.name == camel(member)) {
                faults.push(format!(
                    "named::TABLE lists {}.{member}, which the schema has not",
                    object.name
                ));
            }
        }
    }
    for entry in TABLE {
        if !schema.objects.iter().any(|o| o.name == entry.record) {
            faults.push(format!(
                "named::TABLE has {}, which is no record of the schema",
                entry.record
            ));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The accounts the table names, written down. The fault this catches:
/// an account moved to an entry's `text` (the first test is then content:
/// the member is listed), which is answered as the `#` text of its number.
#[test]
fn the_members_that_are_accounts() {
    let accounts: Vec<String> = TABLE
        .iter()
        .flat_map(|entry| {
            entry
                .accounts
                .iter()
                .map(move |member| format!("{}.{member}", entry.record))
        })
        .collect();
    assert_eq!(
        accounts,
        [
            "TokenInfo.issuer",
            "PendingTransfer.creditor",
            "PendingTransfer.debitor",
            "Held.custodian",
            "TokenGroup.issuer",
            "GroupRow.party",
            "Address.trustee",
            "Address.beneficiary",
            "AppTransfer.by",
            "Draft.account",
            "Draft.beneficiary",
            "StandingPermission.app",
            "BalanceReader.app",
            "Activity.from_holder",
            "Activity.from_owner",
            "Activity.to_holder",
            "Activity.to_owner",
            "Activity.by",
            "Requested.asker",
            "Requested.sender",
            "Requested.user",
        ]
    );
}
